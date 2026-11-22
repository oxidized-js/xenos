use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

use anyhow::{Context, Result};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::header::{CONTENT_TYPE, HeaderName, HeaderValue, SET_COOKIE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use matchit::Router;
use tokio::net::TcpListener;
use tokio::sync::RwLock;

use crate::http::{CoreRequest, CoreResponse, RouteCallback};
use crate::static_files::try_serve_static;

const DEFAULT_MAX_BODY_BYTES: usize = 10 * 1024 * 1024; // 10 MB

struct ServerState {
    routers: HashMap<String, Router<Arc<RouteCallback>>>,
    static_mounts: Vec<(String, PathBuf)>,
    not_found_handler: Option<Arc<RouteCallback>>,
    max_body_bytes: usize,
}

#[derive(Clone)]
pub struct CoreServer {
    state: Arc<RwLock<ServerState>>,
}

impl Default for CoreServer {
    fn default() -> Self {
        Self::new()
    }
}

impl CoreServer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(ServerState {
                routers: HashMap::new(),
                static_mounts: Vec::new(),
                not_found_handler: None,
                max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            })),
        }
    }

    pub async fn set_max_body_size(&self, max_bytes: usize) {
        let mut state = self.state.write().await;
        state.max_body_bytes = max_bytes;
    }

    pub async fn set_not_found(&self, handler: RouteCallback) {
        let mut state = self.state.write().await;
        state.not_found_handler = Some(Arc::new(handler));
    }

    pub async fn route(&self, method: &str, pattern: &str, handler: RouteCallback) -> Result<()> {
        let mut state = self.state.write().await;
        let router = state.routers.entry(method.to_uppercase()).or_default();

        router
            .insert(pattern.to_string(), Arc::new(handler))
            .with_context(|| format!("Invalid route pattern: {}", pattern))?;

        Ok(())
    }

    pub async fn on<F, Fut>(&self, method: &str, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(CoreRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = CoreResponse> + Send + 'static,
    {
        self.route(method, pattern, Box::new(move |req| Box::pin(handler(req)))).await
    }

    pub async fn get<F, Fut>(&self, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(CoreRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = CoreResponse> + Send + 'static,
    {
        self.on("GET", pattern, handler).await
    }

    pub async fn post<F, Fut>(&self, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(CoreRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = CoreResponse> + Send + 'static,
    {
        self.on("POST", pattern, handler).await
    }

    pub async fn put<F, Fut>(&self, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(CoreRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = CoreResponse> + Send + 'static,
    {
        self.on("PUT", pattern, handler).await
    }

    pub async fn patch<F, Fut>(&self, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(CoreRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = CoreResponse> + Send + 'static,
    {
        self.on("PATCH", pattern, handler).await
    }

    pub async fn delete<F, Fut>(&self, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(CoreRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = CoreResponse> + Send + 'static,
    {
        self.on("DELETE", pattern, handler).await
    }

    pub async fn serve_static(&self, url_prefix: &str, dir_path: impl Into<PathBuf>) {
        let mut state = self.state.write().await;
        let clean_prefix = url_prefix.trim_end_matches('/').to_string();
        state.static_mounts.push((clean_prefix, dir_path.into()));
    }

    pub async fn listen(&self, port: u16) -> Result<()> {
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = TcpListener::bind(addr).await.with_context(|| format!("Failed to bind port {}: {}", addr, port))?;

        let state = Arc::clone(&self.state);

        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let _ = stream.set_nodelay(true);

                let io = TokioIo::new(stream);
                let state_for_conn = Arc::clone(&state);

                tokio::spawn(async move {
                    let service = service_fn(move |req: Request<hyper::body::Incoming>| handle_http_request(req, Arc::clone(&state_for_conn)));

                    let _ = http1::Builder::new().pipeline_flush(true).serve_connection(io, service).await;
                });
            }
        });

        Ok(())
    }
}

async fn handle_http_request(
    req: Request<hyper::body::Incoming>, state: Arc<RwLock<ServerState>>,
) -> std::result::Result<Response<Full<Bytes>>, hyper::Error> {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();

    // 1. Check dynamic radix-tree routes
    let (matched_route, max_body_bytes) = {
        let guard = state.read().await;
        let matched = guard.routers.get(&method).and_then(|router| {
            router.at(&path).ok().map(|m| {
                let params: Vec<(String, String)> = m.params.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                (Arc::clone(m.value), params)
            })
        });
        (matched, guard.max_body_bytes)
    };

    if let Some((callback, params)) = matched_route {
        let core_req = match extract_core_request(req, method, path, params, max_body_bytes).await {
            Ok(r) => r,
            Err(status) => return Ok(text_response(status, "Payload Too Large")),
        };

        let core_res = callback(core_req).await;
        return Ok(build_hyper_response(core_res));
    }

    // 2. Check static file mounts
    if method == "GET" || method == "HEAD" {
        let static_mounts = {
            let guard = state.read().await;
            guard.static_mounts.clone()
        };

        if let Some(res) = try_serve_static(&static_mounts, &path).await {
            return Ok(res);
        }
    }

    // 3. Custom 404 handler (if registered), otherwise zero-overhead native 404
    let not_found = {
        let guard = state.read().await;
        guard.not_found_handler.as_ref().map(Arc::clone)
    };

    if let Some(handler) = not_found {
        let core_req = match extract_core_request(req, method, path, Vec::new(), max_body_bytes).await {
            Ok(r) => r,
            Err(status) => return Ok(text_response(status, "Payload Too Large")),
        };

        let core_res = handler(core_req).await;
        return Ok(build_hyper_response(core_res));
    }

    Ok(text_response(StatusCode::NOT_FOUND, "404 Not Found"))
}

async fn extract_core_request(
    req: Request<hyper::body::Incoming>, method: String, path: String, params: Vec<(String, String)>, max_body_bytes: usize,
) -> std::result::Result<CoreRequest, StatusCode> {
    let query: Vec<(String, String)> = req
        .uri()
        .query()
        .map(|q| form_urlencoded::parse(q.as_bytes()).into_owned().collect())
        .unwrap_or_default();

    let mut headers = Vec::with_capacity(req.headers().len());
    for (name, value) in req.headers() {
        if let Ok(val_str) = value.to_str() {
            headers.push((name.as_str().to_lowercase(), val_str.to_string()));
        }
    }

    let body = Limited::new(req.into_body(), max_body_bytes)
        .collect()
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?
        .to_bytes();

    Ok(CoreRequest {
        method,
        path,
        params,
        query,
        headers,
        body,
    })
}

fn build_hyper_response(core_res: CoreResponse) -> Response<Full<Bytes>> {
    let status = core_res.status.and_then(|s| StatusCode::from_u16(s).ok()).unwrap_or(StatusCode::OK);

    let content_type = core_res.content_type.unwrap_or_else(|| "text/plain; charset=utf-8".to_string());

    let mut builder = Response::builder().status(status).header(CONTENT_TYPE, content_type);

    if let Some(res_headers) = core_res.headers {
        for (k, v) in res_headers {
            if let (Ok(h_name), Ok(h_val)) = (HeaderName::from_str(&k), HeaderValue::from_str(&v)) {
                builder = builder.header(h_name, h_val);
            }
        }
    }

    if let Some(cookies) = core_res.cookies {
        for cookie in cookies {
            if let Ok(h_val) = HeaderValue::from_str(&cookie) {
                builder = builder.header(SET_COOKIE, h_val);
            }
        }
    }

    builder
        .body(Full::new(core_res.body))
        .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "Invalid Response"))
}

fn text_response(status: StatusCode, msg: &str) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(Full::new(Bytes::from(msg.to_string())))
        .unwrap()
}
