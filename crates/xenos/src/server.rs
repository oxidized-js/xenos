//! High-performance, thread-per-core web framework built directly on `allspark `and `httparse`
//! eliminating tokio and hyper bloat in favor of zero-copy routing, SIMD-accelerated JSON, and clean attribute macros
//! ## Examples
//! ```rust, no_run
//! use serde::Serialize;
//! use xenos::{get, Json, PathParam, XenosServer};
//!
//! #[derive(Serialize)]
//! struct User {
//!     id: u64,
//!     name: &'static str,
//! }
//!
//! #[get("/users/{id}")]
//! async fn get_user(PathParam(id): PathParam<u64>) -> Json<User> {
//!     Json(User { id, name: "Ada" })
//! }
//!
//! #[xenos::main]
//! async fn main() -> xenos::Result<()> {
//!     let server = XenosServer::new();
//!     server.register_routes().await?;
//!     server.listen(8000).await?;
//!     Ok(())
//! }

use std::any::TypeId;
use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

#[cfg(feature = "tls")]
use allspark::tls;
use crate::conn::{Extensions, Request, Response, RouteCallback, serve_http1_connection};
use bytes::Bytes;
use http::header::HeaderValue;
use http::{Method, StatusCode};
use matchit::Router;
use socket2::{Domain, Protocol, Socket, Type};
use xenos::generate_http_methods;

use crate::router::{RegisteredRoute, Route, RouteEntry, dispatch_request, parse_param_names};
use crate::static_files::StaticMount;
use crate::{Result, XenosError};

const DEFAULT_MAX_BODY_BYTES: usize = 10 * 1024 * 1024;

#[derive(Default)]
struct ServerState {
    routers: Vec<(Method, Router<Route>)>,
    static_mounts: Vec<StaticMount>,
    not_found_handler: Option<RouteCallback>,
    max_body_bytes: usize,
    extensions: Option<Arc<Extensions>>,
}

/// Read only server state
pub(crate) struct FrozenServerState {
    /// `Matchit` routes
    pub(crate) routers: Vec<(Method, Router<Route>)>,
    /// Mount points for static file/directory serving
    pub(crate) static_mounts: Vec<StaticMount>,
    /// Custom not found handler
    pub(crate) not_found_handler: Option<RouteCallback>,
    pub(crate) max_body_bytes: usize,
    pub(crate) extensions: Option<Arc<Extensions>>,
}

#[derive(Clone, Default)]
pub struct XenosServer {
    state: Arc<RwLock<ServerState>>,
}

#[generate_http_methods]
impl XenosServer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(ServerState {
                max_body_bytes: DEFAULT_MAX_BODY_BYTES,
                ..Default::default()
            })),
        }
    }

    //#region Public
    /// Used to manage server state e.g. `context` from `Hono`
    /// ```rust, no_run
    #[doc = include_str!("../examples/app_state.rs")]
    /// ```
    pub fn manage<T: Send + Sync + 'static>(&self, value: T) {
        let mut state = self
            .state
            .write()
            .unwrap();

        let map = state
            .extensions
            .get_or_insert_with(|| Arc::new(HashMap::new()));

        Arc::make_mut(map).insert(TypeId::of::<T>(), Arc::new(value));
    }

    /// Registers the routes collected by `inventory`
    pub async fn register_routes(&self) -> Result<()> {
        for r in inventory::iter::<RegisteredRoute> {
            let entry = match r.middlewares {
                Some(middlewares) => RouteEntry::WithMiddleware {
                    handler: r.handler,
                    middlewares,
                },
                None => {
                    let handler = r.handler;
                    RouteEntry::Dynamic(Box::new(move |req| handler(req)))
                }
            };

            self.insert_entry(r.method, r.pattern, entry).await?;
        }
        Ok(())
    }
	pub async fn listen(&self, port: u16) -> Result<()> {
		let workers = worker_count();
		let shared = self.freeze_state();

		#[cfg(not(target_os = "linux"))]
		let shared_listener = bind_reuse_listener(port)?;

		for _ in 0..workers {
			#[cfg(target_os = "linux")]
			let listener = bind_reuse_listener(port)?;

			#[cfg(not(target_os = "linux"))]
			let listener = shared_listener.try_clone()?;

			let init = Arc::clone(&shared);

			std::thread::spawn(move || {
				allspark::run_worker(listener, move |io| {
					let state = Arc::clone(&init);

					async move {
						let _ = serve_http1_connection(
							crate::conn::ConnStream::Plain(io),
							state.max_body_bytes,

							|method, uri, headers, body| {
								dispatch_request(method, uri, headers, body, &state)
							},
						).await;
					}
				}).unwrap();
			});
		}
		Ok(())
	}

    // pub async fn listen(&self, port: u16) -> Result<()> {
    //     let workers = worker_count();
	//
    //     let shared = self.freeze_state();
	//
    //     for _ in 0..workers {
    //         let listener = bind_reuse_listener(port)?;
	//
    //         let init = Arc::clone(&shared);
	//
    //         std::thread::spawn(move || {
    //             allspark::run_worker(listener, move |io| {
    //                 let state = Arc::clone(&init);
	//
    //                 async move {
    //                     let _ = serve_http1_connection(
    //                         crate::conn::ConnStream::Plain(io),
    //                         state.max_body_bytes,
    //                         |method, uri, headers, body| {
    //                             dispatch_request(method, uri, headers, body, &state)
    //                         },
    //                     )
    //                     .await;
    //                 }
    //             })
    //             .unwrap();
    //         });
    //     }
	//
    //     Ok(())
    // }

    #[cfg(feature = "tls")]
    pub async fn listen_tls(&self, port: u16, mut tls_config: rustls::ServerConfig) -> Result<()> {
        tls_config.alpn_protocols = vec![b"http/1.1".to_vec()];

        let tls_config = Arc::new(tls_config);

        let workers = worker_count();

        let shared = self.freeze_state();

        for _ in 0..workers {
            let listener = bind_reuse_listener(port)?;

            let init = Arc::clone(&shared);

            let worker_tls = Arc::clone(&tls_config);

            std::thread::spawn(move || {
                allspark::run_worker(listener, move |io| {
                    let state = Arc::clone(&init);

                    let conn_tls = Arc::clone(&worker_tls);

                    async move {
                        let Ok(tls_stream) = tls::RtlsStream::accept(io, conn_tls).await
                        else {
                            return;
                        };

                        let _ = serve_http1_connection(
                            xenos::ConnStream::Tls(tls_stream),
                            state.max_body_bytes,
                            |method, uri, headers, body| {
                                dispatch_request(method, uri, headers, body, &state)
                            },
                        )
                        .await;
                    }
                })
                .unwrap();
            });
        }

        Ok(())
    }

    pub async fn static_text(&self, pattern: &str, body: impl Into<Bytes>) -> Result<()> {
        self.static_bytes(pattern, "text/plain; charset=utf-8", body).await
    }

    pub async fn static_json(&self, pattern: &str, body: impl Into<Bytes>) -> Result<()> {
        self.static_bytes(pattern, "application/json", body).await
    }

    pub async fn static_html(&self, pattern: &str, body: impl Into<Bytes>) -> Result<()> {
        self.static_bytes(pattern, "text/html; charset=utf-8", body).await
    }

	/// Convenience function for use with `xenos_addon_node`
    pub async fn on<F, Fut>(&self, method: &str, pattern: &str, handler: F) -> Result<()>
    where
        F: Fn(Request) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Response> + Send + 'static,
    {
        self.route(method, pattern, Box::new(move |req| Box::pin(handler(req))))
            .await
    }

	/// Serves static files or directories
	///
	/// ## Parameters
	/// - `url_prefix`: url path e.g. "http://localhost:8080/files"
	/// - `dir_path`: Path to directory being served
	///
	/// ## Examples
	/// ```rust, no_run
	#[doc = include_str!("../examples/static_files.rs")]
	/// ```
    pub async fn serve_static(&self, url_prefix: &str, dir_path: impl Into<PathBuf>) -> Result<()>{
        let mut state = self
            .state
            .write()
            .unwrap();

        state
            .static_mounts
            .push(StaticMount::new(
                url_prefix
                    .trim_end_matches('/')
                    .to_string(),
                dir_path.into(),
            ));
		Ok(())
    }

    pub async fn set_max_body_size(&self, max_bytes: usize) {
        self.state
            .write()
            .unwrap()
            .max_body_bytes = max_bytes;
    }

    pub async fn set_not_found(&self, handler: RouteCallback) {
        self.state
            .write()
            .unwrap()
            .not_found_handler = Some(handler);
    }

    //#endregion

    //#region Private
    #[doc(hidden)]
    pub(crate) async fn insert_entry(
        &self,
        method: &str,
        pattern: &str,
        entry: RouteEntry,
    ) -> Result<()> {
        let mut state = self
            .state
            .write()
            .unwrap();

        let parsed = Method::from_bytes(
            method
                .to_ascii_uppercase()
                .as_bytes(),
        )
        .unwrap_or(Method::GET);

        let idx = match state.routers.iter().position(|(m, _)| *m == parsed) {
            Some(i) => i,
            None => {
                state.routers.push((parsed, Router::new()));
                state.routers.len() - 1
            }
        };

        let route = Route {
            entry,
            param_names: parse_param_names(pattern),
        };

        state.routers[idx].1.insert(pattern.to_string(), route).map_err(|source| XenosError::InvalidRoute {
                pattern: pattern.to_string(),
                source,
            })?;

        Ok(())
    }

	/// Helper function for `XenosServer::on`
    pub async fn route(&self, method: &str, pattern: &str, handler: RouteCallback) -> Result<()> {
        self.insert_entry(method, pattern, RouteEntry::Dynamic(handler)).await
    }

	/// Helper function to store pre-define HTTP mime types
    async fn static_bytes(
        &self,
        pattern: &str,
        ct: &'static str,
        body: impl Into<Bytes>,
    ) -> Result<()> {
        self.insert_entry(
            "GET",
            pattern,
            RouteEntry::Static {
                status: StatusCode::OK,
                content_type: HeaderValue::from_static(ct),
                body: body.into(),
            },
        )
        .await
    }

    fn freeze_state(&self) -> Arc<FrozenServerState> {
        let mut guard = self
            .state
            .write()
            .unwrap();

        Arc::new(FrozenServerState {
            routers: std::mem::take(&mut guard.routers),
            static_mounts: std::mem::take(&mut guard.static_mounts),
            not_found_handler: guard.not_found_handler.take(),
            max_body_bytes: guard.max_body_bytes,
            extensions: guard.extensions.take(),
        })
    }
    //#endregion
}

/// Defines the number of available worker threads
/// This number can be defined using the environment variable
/// `XENOS_WORKERS`. If this is not set, we default to 4
fn worker_count() -> usize {
    std::env::var("XENOS_WORKERS")
        .ok()
        .and_then(|v| { v.parse::<usize>().ok() })
        .filter(|w| *w > 0)
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
        })
}
fn bind_reuse_listener(port: u16) -> Result<std::net::TcpListener> {
	let addr = SocketAddr::from(([0, 0, 0, 0], port));
	let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))?;

	socket.set_reuse_address(true)?;

	#[cfg(target_os = "linux")]
	socket.set_reuse_port(true)?;

	socket.set_tcp_nodelay(true)?;
	socket.set_nonblocking(true)?;
	socket.bind(&addr.into())?;
	socket.listen(4096)?;

	Ok(socket.into())
}
