use std::any::TypeId;
use crate::{OxideError, Result};
use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::header::{CONTENT_TYPE, HeaderName, HeaderValue, SET_COOKIE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode, Method};
use hyper_util::rt::TokioIo;
use matchit::Router;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use oxide_core::http::Extensions;
use oxide_macros::generate_http_methods;
use crate::http::{BoxFuture, CoreRequest, CoreResponse, RouteCallback};
use crate::static_files::try_serve_static;

const DEFAULT_MAX_BODY_BYTES: usize = 10 * 1024 * 1024; // 10 MB

pub struct RegisteredRoute {
    pub method: &'static str,
    pub pattern: &'static str,
    pub handler: fn(CoreRequest) -> BoxFuture,
}

inventory::collect!(RegisteredRoute);

#[derive(Default)]
struct ServerState {
    routers: HashMap<Method, Router<Arc<RouteCallback>>>,
    /// Mounts for `try_sever_static`
	static_mounts: Vec<(String, PathBuf)>,
    /// Custom 404 handler page
    not_found_handler: Option<Arc<RouteCallback>>,
    max_body_bytes: usize,
	/// Server state
	extensions: Option<Arc<Extensions>>
}

/// Immutable snapshot created once at `listen()`
struct FrozenServerState {
	routers: HashMap<Method, Router<Arc<RouteCallback>>>,
	static_mounts: Vec<(String, PathBuf)>,
	not_found_handler: Option<Arc<RouteCallback>>,
	max_body_bytes: usize,
	extensions: Option<Arc<Extensions>>
}

#[derive(Clone, Default)]
pub struct CoreServer {
    state: Arc<RwLock<ServerState>>,
}

#[generate_http_methods]
impl CoreServer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(ServerState {
                routers: HashMap::new(),
                static_mounts: Vec::new(),
                not_found_handler: None,
                max_body_bytes: DEFAULT_MAX_BODY_BYTES,
	            extensions: None
            })),
        }
    }

	pub async fn manage<T: Send + Sync + 'static>(&self, value: T) {
		let mut state = self.state.write().await;
		let map = state.extensions.get_or_insert_with(|| Arc::new(HashMap::new()));
		Arc::make_mut(map).insert(TypeId::of::<T>(), Arc::new(value));
	}

	pub async fn register_routes(&self) -> Result<()> {
        for r in inventory::iter::<RegisteredRoute> {
            let handler = r.handler;
            self.route(r.method, r.pattern, Box::new(move |req| handler(req))).await?;
        }
        Ok(())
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

	    let parsed_method = Method::from_bytes(method.to_ascii_uppercase().as_bytes()).unwrap_or(Method::GET);

        let router = state.routers.entry(parsed_method).or_default();

        router
            .insert(pattern.to_string(), Arc::new(handler))
            .map_err(|source| OxideError::InvalidRoute {
	            pattern: pattern.to_string(),
	            source
            })?;

        Ok(())
    }

    pub async fn on<F, Fut>(&self, method: &str, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(CoreRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = CoreResponse> + Send + 'static,
    {
        self.route(method, pattern, Box::new(move |req| Box::pin(handler(req)))).await
    }

    pub async fn serve_static(&self, url_prefix: &str, dir_path: impl Into<PathBuf>) {
        let mut state = self.state.write().await;
        let clean_prefix = url_prefix.trim_end_matches('/').to_string();
        state.static_mounts.push((clean_prefix, dir_path.into()));
    }

    pub async fn listen(&self, port: u16) -> Result<()>{
        let addr = SocketAddr::from(([0, 0, 0, 0], port));

        let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;

        socket.set_reuse_address(true)?;

	    // SO_REUSEPORT is only available on Linux
        #[cfg(unix)]
        socket.set_reuse_port(true)?;

        socket.set_nonblocking(true)?;
        socket.bind(&addr.into())?;
        socket.listen(4096)?;

        let listener = TcpListener::from_std(socket.into())?;

	    // Snapshot routes once so every HTTP request runs without locks
	    let frozen = {
		    let mut guard = self.state.write().await;
		    Arc::new(FrozenServerState {
			    routers: std::mem::take(&mut guard.routers),
			    static_mounts: std::mem::take(&mut guard.static_mounts),
			    not_found_handler: guard.not_found_handler.take(),
			    max_body_bytes: guard.max_body_bytes,
			    extensions: guard.extensions.take()
		    })
	    };

        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                let _ = stream.set_nodelay(true);

                let io = TokioIo::new(stream);
                let state_for_conn = Arc::clone(&frozen);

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
    req: Request<hyper::body::Incoming>,
    state: Arc<FrozenServerState>,
) -> std::result::Result<Response<Full<Bytes>>, hyper::Error> {

    let path = req.uri().path();

    // Radix-tree router that hashes `Hyper::Method` without string allocation
	let matched_route = state.routers.get(req.method()).and_then(|router| {
		router.at(path).ok().map(|m| {
			let params: Vec<(String, String)> = m.params
				.iter()
				.map(|(k,v)| (k.to_string(), v.to_string()))
				.collect();
			(Arc::clone(m.value), params)
		})
	});

    if let Some((callback, params)) = matched_route {
        let core_req = match extract_core_request(req, params, state.max_body_bytes, state.extensions.clone()).await {
            Ok(r) => r,
            Err(status) => return Ok(text_response(status, "Payload Too Large")),
        };

        let core_res = callback(core_req).await;
        return Ok(build_hyper_response(core_res));
    }

        // 2. Check static file mounts
        if !state.static_mounts.is_empty() && (req.method() == Method::GET) {
	        if let Some(res) = try_serve_static(&state.static_mounts, &path).await {
		        return Ok(res);
	        }
        }

    if let Some(handler) = &state.not_found_handler {
        let core_req = match extract_core_request(req, Vec::new(), state.max_body_bytes, state.extensions.clone()).await {
            Ok(r) => r,
            Err(status) => return Ok(text_response(status, "Payload Too Large")),
        };

        let core_res = handler(core_req).await;
        return Ok(build_hyper_response(core_res));
    }

    Ok(text_response(StatusCode::NOT_FOUND, "404 Not Found"))
}

async fn extract_core_request(
	req: Request<hyper::body::Incoming>,
	params: Vec<(String, String)>,
	max_body_bytes: usize,
	extensions: Option<Arc<Extensions>>
) -> std::result::Result<CoreRequest, StatusCode> {
	let method = req.method().as_str().to_string();
	let path = req.uri().path().to_string();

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
		extensions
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
