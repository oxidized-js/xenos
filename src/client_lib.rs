//! Uses hyper_util::client::legacy::Client so ythe Rust client maintains persistent keep-alive
//! connections and HTTP/2 multiplexing across calls from JavaScript, returning raw Buffer bytes
//! with minimal copying.
//!
//use crate::types::HttpMethods;
use ::rustls::crypto::ring;
use anyhow::{Context, Result};
use bytes::Bytes;
use http::{HeaderName, HeaderValue, Method, Request, Uri};
use http_body_util::{BodyExt, Full};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::{connect::HttpConnector, Client as HClient};
use hyper_util::rt::TokioExecutor;
use napi::bindgen_prelude::Buffer;
use napi_derive::napi;
use std::collections::HashMap;
use std::str::FromStr;

type PooledClient = HClient<HttpsConnector<HttpConnector>, Full<Bytes>>;

#[napi(object)]
pub struct FetchOptions {
    // pub method: Option<HttpMethods>,
    pub method: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub body: Option<Buffer>,
}

#[napi(object)]
pub struct FetchResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Buffer,
}

#[napi]
pub struct Client {
    client: PooledClient,
}
#[napi]
impl Client {
    #[napi(constructor)]
    /// # Examples
    /// Creates a new pooled HTTP/HTTPS client.
    /// ```rust
    /// #[tokio::test]
    /// async fn test_pure_rust_client() -> Result<()> {
    ///    let client = Client::new()?;
    ///    let res = client.fetch("https://httpbin.org".to_string(), None).await?;
    ///
    ///    assert_eq!(res.status, 200);
    ///     println!("Body: {}", String::from_utf8_lossy(&res.body));
    ///    Ok(())
    /// }
    /// ```
    pub fn new() -> Result<Self> {
        // Install ring as the process-level CryptoProvider (ignore Err if already installed)
        let _ = ring::default_provider().install_default();
        let https = HttpsConnectorBuilder::new()
            .with_webpki_roots()
            .https_or_http()
            .enable_http1()
            .enable_http2()
            .build();

        let client = HClient::builder(TokioExecutor::new()).build(https);

        Ok(Self { client })
    }

    // #[napi]
    pub async fn fetch(&self, url: String, options: Option<FetchOptions>) -> Result<FetchResponse> {
        let uri = Uri::from_str(&url).with_context(|| format!("Invalid URL: {}", url))?;
        let opts = options.unwrap_or(FetchOptions {
            method: None,
            headers: None,
            body: None,
        });

        let method_str = opts.method.unwrap_or_else(|| "GET".to_string());

        let method = Method::from_bytes(method_str.as_bytes()).with_context(|| format!("Invalid HTTP method: {}", method_str))?;

        let mut req_builder = Request::builder().method(method).uri(uri);

        if let Some(headers) = opts.headers {
            for (k, v) in headers {
                let name = HeaderName::from_bytes(k.as_bytes())?;
                let val = HeaderValue::from_str(&v)?;
                req_builder = req_builder.header(name, val);
            }
        }

        let body_bytes = match opts.body {
            Some(buf) => Bytes::from(Vec::from(buf)),
            None => Bytes::new(),
        };

        let req = req_builder.body(Full::new(body_bytes))?;

        let res = self.client.request(req).await.context("HTTP request failed")?;
        let status = res.status().as_u16();

        let mut res_headers = HashMap::new();
        for (k, v) in res.headers() {
            if let Ok(val_str) = v.to_str() {
                res_headers.insert(k.to_string(), val_str.to_string());
            }
        }

        let collected = res.into_body().collect().await?.to_bytes();

        Ok(FetchResponse {
            status,
            headers: res_headers,
            body: Buffer::from(collected.to_vec()),
        })
    }
}

// #[cfg(test)]
// mod tests {
// 	use super::*;
//
// 	#[tokio::test]
// 	async fn test_pure_rust_client() -> Result<()> {
// 		let client = Client::new()?;
// 		let res = client.fetch("https://httpbin.org".to_string(), None).await?;
//
// 		assert_eq!(res.status, 200);
// 		println!("Body: {}", String::from_utf8_lossy(&res.body));
// 		Ok(())
// 	}
// }
