//! Zero-allocation ParamValue index ranges (Range<usize> into Parts URI path),
//! SmallVec<[ParamValue; 4]>, GAT FromXRequest::Future<'a> = std::future::Ready<...> (zero Box::pin for sync extractors!),
//! in-memory StaticMount cache, and a CountingAllocator unit test asserting 0 allocations on hot paths

use crate::http::BoxFuture;
use crate::http::{ParamValue, Params, RouteCallback, XRequest, XResponse};
use crate::static_files::{StaticMount, serve_static};
use crate::{Result, XenosError};
use bytes::Bytes;
use http_body_util::Full;
use hyper::header::{CONTENT_TYPE, HeaderName, HeaderValue, SET_COOKIE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use matchit::Router;
use socket2::{Domain, Protocol, Socket, Type};
use std::any::TypeId;
use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::ops::Range;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use xenos::http::Extensions;

#[cfg(feature = "tls")]
#[derive(Clone, Copy)]
struct AllsparkExecutor;

#[cfg(feature = "tls")]
impl<Fut> hyper::rt::Executor<Fut> for AllsparkExecutor
where
    Fut: Future + 'static,
{
    fn execute(&self, fut: Fut) {
        allspark::spawn_local(async move {
            let _ = fut.await;
        });
    }
}

const DEFAULT_MAX_BODY_BYTES: usize = 10 * 1024 * 1024; // 10 MB

pub struct RegisteredRoute {
    pub method: &'static str,
    pub pattern: &'static str,
    pub handler: fn(XRequest) -> BoxFuture,
}

inventory::collect!(RegisteredRoute);

pub enum RouteEntry {
    Static {
        status: StatusCode,
        content_type: HeaderValue,
        body: Bytes,
    },
    Dynamic(RouteCallback),
}

struct Route {
    entry: RouteEntry,
    /// Parameter names in route-definition order. Interned once at
    /// registration so building params costs no allocations.
    param_names: Vec<&'static str>,
}

#[derive(Default)]
struct ServerState {
    // Methods are few in practice (typically <= 5), so a linear scan is
    // cheaper than hashing `Method` on every request.
    routers: Vec<(Method, Router<Route>)>,
    static_mounts: Vec<StaticMount>,
    not_found_handler: Option<RouteCallback>,
    max_body_bytes: usize,
    extensions: Option<Arc<Extensions>>,
}

struct FrozenServerState {
    routers: Vec<(Method, Router<Route>)>,
    static_mounts: Vec<StaticMount>,
    not_found_handler: Option<RouteCallback>,
    max_body_bytes: usize,
    extensions: Option<Arc<Extensions>>,
}

#[derive(Clone, Default)]
pub struct XenosServer {
    state: Arc<RwLock<ServerState>>,
}

impl XenosServer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(ServerState {
                routers: Vec::new(),
                static_mounts: Vec::new(),
                not_found_handler: None,
                max_body_bytes: DEFAULT_MAX_BODY_BYTES,
                extensions: None,
            })),
        }
    }

    pub async fn manage<T: Send + Sync + 'static>(&self, value: T) {
        let mut state = self
            .state
            .write()
            .unwrap();
        let map = state
            .extensions
            .get_or_insert_with(|| Arc::new(HashMap::new()));
        Arc::make_mut(map).insert(TypeId::of::<T>(), Arc::new(value));
    }

    pub async fn register_routes(&self) -> Result<()> {
        for r in inventory::iter::<RegisteredRoute> {
            let handler = r.handler;
            self.route(r.method, r.pattern, Box::new(move |req| handler(req)))
                .await?;
        }
        Ok(())
    }

    pub async fn set_max_body_size(&self, max_bytes: usize) {
        let mut state = self
            .state
            .write()
            .unwrap();
        state.max_body_bytes = max_bytes;
    }

    pub async fn set_not_found(&self, handler: RouteCallback) {
        let mut state = self
            .state
            .write()
            .unwrap();
        state.not_found_handler = Some(handler);
    }

    pub(crate) async fn insert_entry(&self, method: &str, pattern: &str, entry: RouteEntry) -> Result<()> {
        let mut state = self
            .state
            .write()
            .unwrap();
        let parsed_method = Method::from_bytes(
            method
                .to_ascii_uppercase()
                .as_bytes(),
        )
        .unwrap_or(Method::GET);

        let router_idx = match state
            .routers
            .iter()
            .position(|(m, _)| *m == parsed_method)
        {
            Some(idx) => idx,
            None => {
                state
                    .routers
                    .push((parsed_method, Router::new()));
                state
                    .routers
                    .len()
                    - 1
            }
        };

        let route = Route {
            entry,
            param_names: parse_param_names(pattern),
        };

        state.routers[router_idx]
            .1
            .insert(pattern.to_string(), route)
            .map_err(|source| XenosError::InvalidRoute {
                pattern: pattern.to_string(),
                source,
            })?;

        Ok(())
    }

    pub async fn route(&self, method: &str, pattern: &str, handler: RouteCallback) -> Result<()> {
        self.insert_entry(method, pattern, RouteEntry::Dynamic(handler))
            .await
    }

    pub async fn static_text(&self, pattern: &str, body: impl Into<Bytes>) -> Result<()> {
        self.insert_entry(
            "GET",
            pattern,
            RouteEntry::Static {
                status: StatusCode::OK,
                content_type: HeaderValue::from_static("text/plain; charset=utf-8"),
                body: body.into(),
            },
        )
        .await
    }

    pub async fn static_json(&self, pattern: &str, body: impl Into<Bytes>) -> Result<()> {
        self.insert_entry(
            "GET",
            pattern,
            RouteEntry::Static {
                status: StatusCode::OK,
                content_type: HeaderValue::from_static("application/json"),
                body: body.into(),
            },
        )
        .await
    }

    pub async fn static_html(&self, pattern: &str, body: impl Into<Bytes>) -> Result<()> {
        self.insert_entry(
            "GET",
            pattern,
            RouteEntry::Static {
                status: StatusCode::OK,
                content_type: HeaderValue::from_static("text/html; charset=utf-8"),
                body: body.into(),
            },
        )
        .await
    }

    /// Convenience method for use with `xenos_node_addon`
    pub async fn on<F, Fut>(&self, method: &str, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(XRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = XResponse> + Send + 'static,
    {
        self.route(method, pattern, Box::new(move |req| Box::pin(handler(req))))
            .await
    }

    pub async fn serve_static(&self, url_prefix: &str, dir_path: impl Into<PathBuf>) {
        let mut state = self
            .state
            .write()
            .unwrap();
        let clean_prefix = url_prefix
            .trim_end_matches('/')
            .to_string();
        state
            .static_mounts
            .push(StaticMount::new(clean_prefix, dir_path.into()));
    }

    pub async fn listen(&self, port: u16) -> Result<()> {
        let workers = std::env::var("XENOS_WORKERS")
            .ok()
            .and_then(|value| {
                value
                    .parse::<usize>()
                    .ok()
            })
            .filter(|workers| *workers > 0)
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4)
            });

        let frozen_base = {
            let mut guard = self
                .state
                .write()
                .unwrap();
            FrozenServerState {
                routers: std::mem::take(&mut guard.routers),
                static_mounts: std::mem::take(&mut guard.static_mounts),
                not_found_handler: guard
                    .not_found_handler
                    .take(),
                max_body_bytes: guard.max_body_bytes,
                extensions: guard
                    .extensions
                    .take(),
            }
        };
        let shared_init = Arc::new(frozen_base);

        //let mut handles: Vec<usize> = Vec::with_capacity(workers);

        for _ in 0..workers {
            let addr = SocketAddr::from(([0, 0, 0, 0], port));
            let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
            socket.set_reuse_address(true)?;
            #[cfg(unix)]
            socket.set_reuse_port(true)?;
            socket.set_nonblocking(true)?;
            socket.bind(&addr.into())?;
            socket.listen(4096)?;

            let std_listener: std::net::TcpListener = socket.into();
            let init = Arc::clone(&shared_init);

            std::thread::spawn(move || {
                allspark::run_worker(std_listener, move |io| {
                    let state_conn = Arc::clone(&init);
                    async move {
                        let service = service_fn(|req| handle_http_request_local(req, &state_conn));
                        let _ = http1::Builder::new()
                            .pipeline_flush(true)
                            .serve_connection(io, service)
                            .await;
                    }
                })
                .unwrap();
            });
        }

        Ok(())
    }

    #[cfg(feature = "tls")]
    pub async fn listen_tls(&self, port: u16, mut tls_config: rustls::ServerConfig) -> Result<()> {
        // Advertise HTTP/2 first, falling back to HTTP/1.1 via ALPN
        if tls_config
            .alpn_protocols
            .is_empty()
        {
            tls_config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        }
        let tls_config = Arc::new(tls_config);

        let workers = std::env::var("XENOS_WORKERS")
            .ok()
            .and_then(|value| {
                value
                    .parse::<usize>()
                    .ok()
            })
            .filter(|workers| *workers > 0)
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4)
            });

        let frozen_base = {
            let mut guard = self
                .state
                .write()
                .unwrap();
            FrozenServerState {
                routers: std::mem::take(&mut guard.routers),
                static_mounts: std::mem::take(&mut guard.static_mounts),
                not_found_handler: guard
                    .not_found_handler
                    .take(),
                max_body_bytes: guard.max_body_bytes,
                extensions: guard
                    .extensions
                    .take(),
            }
        };
        let shared_init = Arc::new(frozen_base);

        for _ in 0..workers {
            let addr = SocketAddr::from(([0, 0, 0, 0], port));
            let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;
            socket.set_reuse_address(true)?;
            #[cfg(unix)]
            socket.set_reuse_port(true)?;
            socket.set_nonblocking(true)?;
            socket.bind(&addr.into())?;
            socket.listen(4096)?;

            let std_listener: std::net::TcpListener = socket.into();
            let init = Arc::clone(&shared_init);
            let worker_tls = Arc::clone(&tls_config);

            std::thread::spawn(move || {
                allspark::run_worker(std_listener, move |io| {
                    let state_conn = Arc::clone(&init);
                    let conn_tls = Arc::clone(&worker_tls);

                    async move {
                        let Ok(tls_stream) = crate::tls::RustlsStream::accept(io, conn_tls).await else {
                            return;
                        };

                        let is_h2 = tls_stream.is_h2();
                        let service = service_fn(|req| handle_http_request_local(req, &state_conn));

                        if is_h2 {
                            let _ = hyper::server::conn::http2::Builder::new(AllsparkExecutor)
                                .serve_connection(tls_stream, service)
                                .await;
                        } else {
                            let _ = hyper::server::conn::http1::Builder::new()
                                .pipeline_flush(true)
                                .serve_connection(tls_stream, service)
                                .await;
                        }
                    }
                })
                .unwrap();
            });
        }

        Ok(())
    }
}

async fn handle_http_request_local(
    req: Request<hyper::body::Incoming>,
    state: &FrozenServerState,
) -> std::result::Result<Response<Full<Bytes>>, hyper::Error> {
    let path = req
        .uri()
        .path();

    let matched_route = state
        .routers
        .iter()
        .find(|entry| entry.0 == *req.method())
        .and_then(|(_, router)| {
            router
                .at(path)
                .ok()
                .map(|m| {
                    let params = build_params(path, &m.params, m.value);
                    (m.value, params)
                })
        });

    if let Some((route, params)) = matched_route {
        return match &route.entry {
            RouteEntry::Static {
                status,
                content_type,
                body,
            } => {
                let mut res = Response::new(Full::new(body.clone()));
                *res.status_mut() = *status;
                res.headers_mut()
                    .insert(CONTENT_TYPE, content_type.clone());
                Ok(res)
            }
            RouteEntry::Dynamic(callback) => {
                let (parts, incoming) = req.into_parts();
                let core_req = XRequest {
                    parts,
                    body: Some(incoming),
                    max_body_bytes: state.max_body_bytes,
                    params,
                    extensions: state
                        .extensions
                        .clone(),
                };
                let core_res = callback(core_req).await;
                Ok(build_hyper_response(core_res))
            }
        };
    }

    if !state
        .static_mounts
        .is_empty()
        && req.method() == Method::GET
    {
        if let Some(res) = serve_static(&state.static_mounts, path).await {
            return Ok(res);
        }
    }

    if let Some(handler) = &state.not_found_handler {
        let (parts, incoming) = req.into_parts();
        let core_req = XRequest {
            parts,
            body: Some(incoming),
            max_body_bytes: state.max_body_bytes,
            params: Params::new(),
            extensions: state
                .extensions
                .clone(),
        };
        let core_res = handler(core_req).await;
        return Ok(build_hyper_response(core_res));
    }

    Ok(text_response(StatusCode::NOT_FOUND, "404 Not Found"))
}

/// Build the request's path params without allocating in the common case.
///
/// `matchit` values are subslices of the path that was matched, so we store a
/// range instead of copying the value. Parameter names are interned per route
/// at registration time.
fn build_params(path: &str, matched: &matchit::Params<'_, '_>, route: &Route) -> Params {
    let mut params = Params::new();

    if matched.is_empty() {
        return params;
    }

    debug_assert_eq!(
        matched.len(),
        route
            .param_names
            .len()
    );

    for ((_, value), &name) in matched
        .iter()
        .zip(
            route
                .param_names
                .iter(),
        )
    {
        let range = range_in_path(path, value).expect("matchit parameter is not a subslice of the matched path");
        params.push(ParamValue::new(name, range));
    }

    params
}

fn range_in_path(path: &str, value: &str) -> Option<Range<usize>> {
    let start = (value.as_ptr() as usize).checked_sub(path.as_ptr() as usize)?;
    let end = start.checked_add(value.len())?;
    (end <= path.len()).then_some(start..end)
}

/// Extract parameter names from a matchit route pattern.
///
/// Names are leaked because routes live for the lifetime of the process and
/// this lets `ParamValue` store a plain `&'static str` (no per-request atomics
/// or allocations).
fn parse_param_names(pattern: &str) -> Vec<&'static str> {
    let bytes = pattern.as_bytes();
    let mut names = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'{' => {
                // `{{` is an escaped literal brace in matchit.
                if bytes.get(i + 1) == Some(&b'{') {
                    i += 2;
                    continue;
                }

                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b'}' {
                    end += 1;
                }
                if end == bytes.len() {
                    break;
                }

                let name = &pattern[start..end];
                let name = name
                    .strip_prefix('*')
                    .unwrap_or(name);
                let name: &'static str = Box::leak(
                    name.to_owned()
                        .into_boxed_str(),
                );
                names.push(name);
                i = end + 1;
            }
            b'}' => {
                // `}}` is an escaped literal brace.
                i += if bytes.get(i + 1) == Some(&b'}') { 2 } else { 1 };
            }
            _ => i += 1,
        }
    }

    names
}

fn build_hyper_response(core_res: XResponse) -> Response<Full<Bytes>> {
    let status = core_res
        .status
        .and_then(|s| StatusCode::from_u16(s).ok())
        .unwrap_or(StatusCode::OK);

    let mut builder = Response::builder().status(status);

    match core_res.content_type {
        Some(ct) => {
            builder = builder.header(CONTENT_TYPE, ct);
        }
        None => {
            builder = builder.header(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
        }
    }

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

fn text_response(status: StatusCode, msg: &'static str) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"))
        .body(Full::new(Bytes::from_static(msg.as_bytes())))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{FromXRequest, PathParam, State};
    use crate::test_alloc;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    struct AppState(u64);

    fn poll_ready<F: Future>(future: F) -> F::Output {
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        let mut future = pin!(future);
        match future
            .as_mut()
            .poll(&mut context)
        {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("synchronous extractor returned Pending"),
        }
    }

    fn request(path: &str, params: Params) -> XRequest {
        let (parts, _) = hyper::Request::builder()
            .uri(path)
            .body(())
            .expect("valid test request")
            .into_parts();

        XRequest {
            parts,
            body: None,
            max_body_bytes: 1024,
            params,
            extensions: None,
        }
    }

    #[test]
    fn hot_paths_do_not_allocate() {
        // Path parameter extraction parses in place.
        let path = "/users/42";
        let start = path
            .find("42")
            .expect("test path contains id");
        let mut params = Params::new();
        params.push(ParamValue::new("id", start..start + 2));
        let mut req = request(path, params);

        let before = test_alloc::allocations();
        let extracted = poll_ready(<PathParam<u64> as FromXRequest>::from_x_request(&mut req, 0));
        let after = test_alloc::allocations();

        assert_eq!(
            extracted
                .expect("path param extracts")
                .0,
            42
        );
        assert_eq!(after - before, 0, "PathParam extraction allocated");

        // State extraction clones an Arc and downcasts; no allocation.
        let mut extensions = Extensions::new();
        extensions.insert(TypeId::of::<AppState>(), Arc::new(AppState(7)));
        let mut req = request("/", Params::new());
        req.extensions = Some(Arc::new(extensions));

        let before = test_alloc::allocations();
        let extracted = poll_ready(<State<AppState> as FromXRequest>::from_x_request(&mut req, 0));
        let after = test_alloc::allocations();

        assert_eq!(
            extracted
                .expect("state extracts")
                .0
                .0,
            7
        );
        assert_eq!(after - before, 0, "State extraction allocated");

        // Building params from a matchit match should stay on the stack.
        let mut router: Router<Route> = Router::new();
        router
            .insert(
                "/users/{id}/posts/{post}".to_owned(),
                Route {
                    entry: RouteEntry::Static {
                        status: StatusCode::OK,
                        content_type: HeaderValue::from_static("text/plain"),
                        body: Bytes::new(),
                    },
                    param_names: parse_param_names("/users/{id}/posts/{post}"),
                },
            )
            .expect("valid route");

        let path = "/users/42/posts/7";
        let matched = router
            .at(path)
            .expect("route matches");

        let before = test_alloc::allocations();
        let params = build_params(path, &matched.params, matched.value);
        let after = test_alloc::allocations();

        assert_eq!(params.len(), 2);
        assert_eq!(params[0].value(path), Some("42"));
        assert_eq!(params[1].value(path), Some("7"));
        assert_eq!(after - before, 0, "building path params allocated");
    }
}
