use std::sync::Arc;

use bytes::Bytes;
use hyper::header::HeaderValue;
use napi::bindgen_prelude::*;
use napi::threadsafe_function::ThreadsafeFunction;
use napi_derive::napi;
use xenos::{BoxFuture, XRequest, XResponse, XenosServer};

#[napi(object)]
pub struct XenosRequest {
    pub method: String,
    pub path: String,
    pub params: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Option<Buffer>,
}

#[napi(object)]
pub struct XenosResponse {
    pub status: Option<u16>,
    pub body: Buffer,
    pub content_type: Option<String>,
    pub headers: Option<Vec<(String, String)>>,
    pub cookies: Option<Vec<String>>,
}

type RouteCallback = ThreadsafeFunction<XenosRequest, Promise<XenosResponse>, XenosRequest, Status, false>;

fn wrap_ts_callback(handler: RouteCallback) -> Box<dyn Fn(XRequest) -> BoxFuture + Send + Sync> {
    let ts_callback = Arc::new(handler);
    Box::new(move |mut req: XRequest| {
        let ts_callback = Arc::clone(&ts_callback);
        Box::pin(async move {
            let method = req
                .method()
                .to_string();
            let path = req
                .path()
                .to_string();

            let query: Vec<(String, String)> = match req
                .parts
                .uri
                .query()
            {
                Some(q) => form_urlencoded::parse(q.as_bytes())
                    .into_owned()
                    .collect(),
                None => Vec::new(), // 0 heap allocations when no query string!
            };

            let mut headers = Vec::with_capacity(
                req.parts
                    .headers
                    .len(),
            );
            for (name, value) in &req
                .parts
                .headers
            {
                if let Ok(val_str) = value.to_str() {
                    headers.push((
                        name.as_str()
                            .to_string(),
                        val_str.to_string(),
                    ));
                }
            }

            // Skip reading body completely on GET / HEAD requests!
            let body = if req
                .parts
                .method
                == hyper::Method::GET
                || req
                    .parts
                    .method
                    == hyper::Method::HEAD
            {
                None
            } else {
                match req
                    .bytes()
                    .await
                {
                    Ok(b) if !b.is_empty() => Some(Buffer::from(b.to_vec())),
                    Ok(_) => None,
                    Err(resp) => return resp,
                }
            };

            let native_req = XenosRequest {
                method,
                path,
                params: req.param_pairs(),
                query,
                headers,
                body,
            };

            match ts_callback
                .call_async(native_req)
                .await
            {
                Ok(promise) => match promise.await {
                    Ok(res) => XResponse {
                        status: Some(
                            res.status
                                .unwrap_or(200),
                        ),
                        body: Bytes::from(
                            res.body
                                .to_vec(),
                        ),
                        content_type: res
                            .content_type
                            .and_then(|ct| HeaderValue::from_str(&ct).ok()),
                        headers: res.headers,
                        cookies: res.cookies,
                    },
                    Err(e) => XResponse::text(e.to_string()).status(500),
                },
                Err(e) => XResponse::text(e.to_string()).status(500),
            }
        })
    })
}

#[napi]
pub struct Server {
    inner: XenosServer,
}

#[napi]
impl Server {
    #[napi(constructor)]
    pub fn new() -> Self {
        Self {
            inner: XenosServer::new(),
        }
    }

    #[napi(ts_args_type = "method: string, pattern: string, handler: (req: XenosRequest) => Promise<XenosResponse>")]
    pub async fn route(&self, method: String, pattern: String, handler: RouteCallback) -> Result<()> {
        self.inner
            .route(&method, &pattern, wrap_ts_callback(handler))
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    /// Fast-path static text route served directly by Rust (zero JS roundtrips — matches/beats Bun.serve static routes)
    #[napi]
    pub async fn static_text(&self, pattern: String, body: String) -> Result<()> {
        self.inner
            .static_text(&pattern, body)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    /// Fast-path static JSON route served directly by Rust (zero JS roundtrips)
    #[napi]
    pub async fn static_json(&self, pattern: String, json_body: String) -> Result<()> {
        self.inner
            .static_json(&pattern, json_body)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi(ts_args_type = "handler: (req: XenosRequest) => Promise<XenosResponse>")]
    pub async fn set_not_found(&self, handler: RouteCallback) -> Result<()> {
        self.inner
            .set_not_found(wrap_ts_callback(handler))
            .await;
        Ok(())
    }

    #[napi]
    pub async fn set_max_body_size(&self, max_bytes: u32) -> Result<()> {
        self.inner
            .set_max_body_size(max_bytes as usize)
            .await;
        Ok(())
    }

    #[napi]
    pub async fn serve_static(&self, url_prefix: String, dir_path: String) -> Result<()> {
        self.inner
            .serve_static(&url_prefix, dir_path)
            .await;
        Ok(())
    }

    #[napi]
    pub async fn listen(&self, port: u16) -> Result<()> {
        self.inner
            .listen(port)
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }
}
