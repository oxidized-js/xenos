//! An asynchronous HTTP client built on Hyper and Tokio.

use bytes::Bytes;
use http::{HeaderMap, Method, Request, StatusCode, Uri};
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::{
    client::legacy::{Client, Error as HyperClientError, connect::HttpConnector},
    rt::TokioExecutor,
};
use serde::de::DeserializeOwned;
use std::{error::Error, fmt};

type RequestBody = Full<Bytes>;
type HttpsClient = Client<HttpsConnector<HttpConnector>, RequestBody>;

/// A reusable HTTP/HTTPS client.
#[derive(Clone)]
pub struct XenosClient {
    inner: HttpsClient,
}

impl XenosClient {
    /// Creates a client that accepts HTTP and HTTPS URLs.
    pub fn new() -> Self {
        let connector = HttpsConnectorBuilder::new().with_webpki_roots().https_or_http().enable_http1().build();
        let inner = Client::builder(TokioExecutor::new()).build(connector);
        Self { inner }
    }

    /// Sends an HTTP request with an arbitrary method, URI, headers, and body.
    pub async fn send(&self, request: Request<Bytes>) -> Result<XenosResponse, ClientError> {
        let request = request.map(Full::new);
        let response = self.inner.request(request).await.map_err(ClientError::Request)?;
        collect_response(response).await
    }

    /// Sends a GET request to the given URI.
    pub async fn get(&self, uri: Uri) -> Result<XenosResponse, ClientError> {
        let request = Request::builder().method(Method::GET).uri(uri).body(Bytes::new()).map_err(ClientError::Build)?;
        self.send(request).await
    }

    /// Sends a POST request with a body to the given URI.
    pub async fn post(&self, uri: Uri, body: impl Into<Bytes>) -> Result<XenosResponse, ClientError> {
        let request = Request::builder().method(Method::POST).uri(uri).body(body.into()).map_err(ClientError::Build)?;
        self.send(request).await
    }
}

impl Default for XenosClient {
    fn default() -> Self {
        Self::new()
    }
}

/// A fully collected HTTP response.
#[derive(Debug)]
pub struct XenosResponse {
    /// HTTP status code.
    pub status: StatusCode,
    /// Response headers.
    pub headers: HeaderMap,
    /// Response body bytes.
    pub body: Bytes,
}

impl XenosResponse {
    /// Interprets the response body as UTF-8 text.
    pub fn text(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&self.body)
    }

    /// Deserializes the response body as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }
}

/// Errors that can occur while building a request, sending it, or reading its response.
#[derive(Debug)]
pub enum ClientError {
    Build(http::Error),
    Request(HyperClientError),
    Read(hyper::Error),
}

impl fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Build(error) => write!(formatter, "failed to build request: {error}"),
            Self::Request(error) => write!(formatter, "request failed: {error}"),
            Self::Read(error) => write!(formatter, "failed to read response body: {error}"),
        }
    }
}

impl Error for ClientError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Build(error) => Some(error),
            Self::Request(error) => Some(error),
            Self::Read(error) => Some(error),
        }
    }
}

async fn collect_response(response: hyper::Response<Incoming>) -> Result<XenosResponse, ClientError> {
    let (parts, body) = response.into_parts();
    let body = body.collect().await.map_err(ClientError::Read)?.to_bytes();

    Ok(XenosResponse {
        status: parts.status,
        headers: parts.headers,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[tokio::test]
    async fn get_reads_status_headers_and_body() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind test listener");
        let address = listener.local_addr().expect("listener address");
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept client");
            let mut request = vec![0; 1024];
            let _ = stream.read(&mut request).await.expect("read request");
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok")
                .await
                .expect("write response");
        });

        let uri = format!("http://{address}/").parse().expect("valid URI");
        let response = XenosClient::new().get(uri).await.expect("GET succeeds");

        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(response.headers["content-type"], "text/plain");
        assert_eq!(response.text().expect("UTF-8 response"), "ok");
        server.await.expect("test server completes");
    }

    #[test]
    fn response_deserializes_json() {
        #[derive(serde::Deserialize, PartialEq, Debug)]
        struct Payload {
            value: u32,
        }

        let response = XenosResponse {
            status: StatusCode::OK,
            headers: HeaderMap::new(),
            body: Bytes::from_static(br#"{"value":7}"#),
        };

        assert_eq!(response.json::<Payload>().unwrap(), Payload { value: 7 });
    }
}
