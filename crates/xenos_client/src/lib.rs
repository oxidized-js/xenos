//! An asynchronous HTTP client built on Hyper and Allspark.

use allspark::{
    MioIo,
    tls::{TlsClientConfig, TlsStream},
};
use bytes::Bytes;
use http::{HeaderMap, Method, Request, StatusCode, Uri};
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::rt::{Executor, Read, Write};
use hyper_util::client::legacy::{
    Client, Error as HyperClientError,
    connect::{Connected, Connection},
};
use serde::de::DeserializeOwned;
use std::{
    error::Error,
    fmt,
    future::Future,
    io,
    net::ToSocketAddrs,
    pin::Pin,
    task::{Context, Poll},
};
use tower_service::Service;

type RequestBody = Full<Bytes>;
type HttpsClient = Client<AllsparkConnector, RequestBody>;

/// A reusable HTTP/HTTPS client.
#[derive(Clone)]
pub struct XenosClient {
    inner: HttpsClient,
}

#[derive(Clone)]
struct AllsparkConnector {
    tls_config: TlsClientConfig,
}

#[derive(Clone, Copy)]
struct AllsparkExecutor;

impl<Fut> Executor<Fut> for AllsparkExecutor
where
    Fut: Future + 'static,
{
    fn execute(&self, future: Fut) {
        allspark::spawn_local(async move {
            future.await;
        });
    }
}

enum ClientIo {
    Plain(MioIo),
    Tls(TlsStream),
}

impl Service<Uri> for AllsparkConnector {
    type Response = ClientIo;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, uri: Uri) -> Self::Future {
        let tls_config = self
            .tls_config
            .clone();
        Box::pin(async move {
            let scheme = uri
                .scheme_str()
                .unwrap_or("http");
            let host = uri
                .host()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "URI has no host"))?
                .to_owned();
            let port = uri
                .port_u16()
                .unwrap_or(match scheme {
                    "http" => 80,
                    "https" => 443,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!("unsupported URI scheme: {scheme}"),
                        ));
                    }
                });
	        let address = allspark::spawn_blocking(move || {
		        let mut addrs: Vec<_> = (host.as_str(), port).to_socket_addrs()?.collect();
		        addrs.sort_by_key(|a| a.is_ipv6()); // Prefer IPv4 first
		        addrs
			        .into_iter()
			        .next()
			        .ok_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "host resolved to no addresses"))
	        }).await?;

            let host = uri
                .host()
                .expect("host was validated")
                .to_owned();
            let io = MioIo::connect(address).await?;
            match scheme {
                "http" => Ok(ClientIo::Plain(io)),
                "https" => Ok(ClientIo::Tls(TlsStream::connect(io, &tls_config, host).await?)),
                _ => Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("unsupported URI scheme: {scheme}"),
                )),
            }
        })
    }
}

impl Connection for ClientIo {
    fn connected(&self) -> Connected {
        Connected::new()
    }
}

impl Read for ClientIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: hyper::rt::ReadBufCursor<'_>,
    ) -> Poll<io::Result<()>> {
        match self
            .as_mut()
            .get_mut()
        {
            ClientIo::Plain(io) => Pin::new(io).poll_read(cx, buf),
            ClientIo::Tls(io) => Pin::new(io).poll_read(cx, buf),
        }
    }
}

impl Write for ClientIo {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        match self
            .as_mut()
            .get_mut()
        {
            ClientIo::Plain(io) => Pin::new(io).poll_write(cx, buf),
            ClientIo::Tls(io) => Pin::new(io).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self
            .as_mut()
            .get_mut()
        {
            ClientIo::Plain(io) => Pin::new(io).poll_flush(cx),
            ClientIo::Tls(io) => Pin::new(io).poll_flush(cx),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self
            .as_mut()
            .get_mut()
        {
            ClientIo::Plain(io) => Pin::new(io).poll_shutdown(cx),
            ClientIo::Tls(io) => Pin::new(io).poll_shutdown(cx),
        }
    }
}

/// ## Examples
/// ``` rust
/// use http::{Uri};
///
/// #[allspark::main]
/// async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
///     let uri = "https://example.com".parse::<Uri>().unwrap();
/// 	let response = xenos_client::XenosClient::new().get(uri).await?;
///
///     if response.status != 200 {
/// 		eprint!("Error!");
/// 	}
///
/// 	println!("status: {}", response.status);
/// 	println!("{}", response.text()?);
/// 	Ok(())
/// }
/// ```
impl XenosClient {
    /// Creates a client that accepts HTTP and HTTPS URLs.
    pub fn new() -> Self {
        let connector = AllsparkConnector {
            tls_config: TlsClientConfig::default(),
        };
        let inner = Client::builder(AllsparkExecutor).pool_max_idle_per_host(0).build(connector);
        Self { inner }
    }

    /// Sends an HTTP request with an arbitrary method, URI, headers, and body.
    pub async fn send(&self, request: Request<Bytes>) -> Result<XenosResponse, ClientError> {
        let request = request.map(Full::new);
        let response = self
            .inner
            .request(request)
            .await
            .map_err(ClientError::Request)?;
        collect_response(response).await
    }

    /// Sends a GET request to the given URI.
    pub async fn get(&self, uri: Uri) -> Result<XenosResponse, ClientError> {
        let request = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .body(Bytes::new())
            .map_err(ClientError::Build)?;
        self.send(request)
            .await
    }

    /// Sends a POST request with a body to the given URI.
    pub async fn post(&self, uri: Uri, body: impl Into<Bytes>) -> Result<XenosResponse, ClientError> {
        let request = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .body(body.into())
            .map_err(ClientError::Build)?;
        self.send(request)
            .await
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
    let body = body
        .collect()
        .await
        .map_err(ClientError::Read)?
        .to_bytes();

    Ok(XenosResponse {
        status: parts.status,
        headers: parts.headers,
        body,
    })
}

#[cfg(test)]
mod tests {
	use super::*;
	use allspark::TcpListener;

	#[allspark::test]
	async fn get_reads_status_headers_and_body() {
		let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
		let address = listener.local_addr().expect("listener address");

		allspark::spawn_local(async move {
			let (mut stream, _) = listener.accept().await.expect("accept client");
			let mut request = vec![0; 1024];
			let _ = stream.read(&mut request).await.expect("read request");
			stream
				.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok")
				.await
				.expect("write response");
		});

		let uri: Uri = format!("http://{address}/").parse().expect("valid URI");
		let response = XenosClient::new()
			.get(uri)
			.await
			.expect("GET succeeds");

		assert_eq!(response.status, StatusCode::OK);
		assert_eq!(response.headers["content-type"], "text/plain");
		assert_eq!(response.text().expect("UTF-8 response"), "ok");
	}

	#[allspark::test]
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

