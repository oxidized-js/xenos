#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::collections::HashMap;
use std::sync::Arc;
use std::vec;

use bytes::Bytes;
use napi::bindgen_prelude::*;
use napi::threadsafe_function::ThreadsafeFunction;
use napi_derive::napi;
use oxide_core::{BoxFuture, CoreRequest, CoreResponse, CoreServer};

#[napi(object)]
/// Constructing a V8 Object from a Rust HashMap inside napi-rs
/// requires hashing and inserting every key on the V8 main thread.
/// Passing flat Vec<(String, String)> arrays (which are empty Vec::new()
/// with zero heap allocation when unused) and lazily turning them into
/// objects via a get headers() getter in TypeScript cuts FFI overhead dramatically:
pub struct OxideRequest {
    pub method: String,
    pub path: String,
    pub params: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Option<Buffer>,
}

#[napi(object)]
pub struct OxideResponse {
    // Optional in TS -> defaults to 200 in Rust!
    pub status: Option<u16>,
    pub body: Buffer,
    pub content_type: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub cookies: Option<Vec<String>>,
}

type RouteCallback = ThreadsafeFunction<OxideRequest, Promise<OxideResponse>, OxideRequest, Status, false>;

fn wrap_ts_callback(handler: RouteCallback) -> Box<dyn Fn(CoreRequest) -> BoxFuture + Send + Sync> {
    let ts_callback = Arc::new(handler);
    Box::new(move |req: CoreRequest| {
        let ts_callback = Arc::clone(&ts_callback);
        Box::pin(async move {
            let native_req = OxideRequest {
                method: req.method,
                path: req.path,
                params: req.params.into_iter().collect(),
                query: req.query.into_iter().collect(),
                headers: req.headers.into_iter().collect(),
                body: Option::from(Buffer::from(req.body.to_vec())),
            };

            match ts_callback.call_async(native_req).await {
                Ok(promise) => match promise.await {
                    Ok(res) => CoreResponse {
                        status: Some(res.status.unwrap()),
                        body: Bytes::copy_from_slice(&res.body),
                        content_type: res.content_type,
                        headers: res.headers,
                        cookies: res.cookies,
                    },
                    Err(e) => CoreResponse {
                        status: Some(500),
                        body: Bytes::from(e.to_string()),
                        ..Default::default()
                    },
                },
                Err(e) => CoreResponse {
                    status: Some(500),
                    body: Bytes::from(e.to_string()),
                    ..Default::default()
                },
            }
        })
    })
}
#[napi]
pub struct Server {
    inner: CoreServer,
}

#[napi]
impl Server {
    #[napi(constructor)]
    pub fn new() -> Self {
        Self { inner: CoreServer::new() }
    }

    #[napi(ts_args_type = "method: string, pattern: string, handler: (req: OxideRequest) => Promise<OxideResponse>")]
    pub async fn route(&self, method: String, pattern: String, handler: RouteCallback) -> Result<()> {
        let ts_callback = Arc::new(handler);

        self.inner
            .route(
                &method,
                &pattern,
                Box::new(move |req: CoreRequest| {
                    let ts_callback = Arc::clone(&ts_callback);
                    Box::pin(async move {
                        let native_req = OxideRequest {
                            method: req.method,
                            path: req.path,
                            params: req.params,
                            query: req.query,
                            headers: req.headers,
                            body: Some(Buffer::from(req.body.to_vec())),
                        };

                        match ts_callback.call_async(native_req).await {
                            Ok(promise) => match promise.await {
                                Ok(res) => CoreResponse {
                                    status: Some(res.status.unwrap()),
                                    body: Bytes::copy_from_slice(&res.body),
                                    content_type: res.content_type,
                                    headers: res.headers,
                                    cookies: res.cookies,
                                },
                                Err(e) => CoreResponse {
                                    status: Some(500),
                                    body: Bytes::from(e.to_string()),
                                    ..Default::default()
                                },
                            },
                            Err(e) => CoreResponse {
                                status: Some(500),
                                body: Bytes::from(e.to_string()),
                                ..Default::default()
                            },
                        }
                    })
                }),
            )
            .await
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi(ts_args_type = "handler: (req: OxideRequest) => Promise<OxideResponse>")]
    pub async fn set_not_found(&self, handler: RouteCallback) -> Result<()> {
        self.inner.set_not_found(wrap_ts_callback(handler)).await;
        Ok(())
    }

    #[napi]
    pub async fn set_max_body_size(&self, max_bytes: u32) -> Result<()> {
        self.inner.set_max_body_size(max_bytes as usize).await;
        Ok(())
    }

    #[napi]
    pub async fn serve_static(&self, url_prefix: String, dir_path: String) -> Result<()> {
        self.inner.serve_static(&url_prefix, dir_path).await;
        Ok(())
    }

    #[napi]
    pub async fn listen(&self, port: u16) -> Result<()> {
        self.inner.listen(port).await.map_err(|e| Error::from_reason(e.to_string()))
    }
}
