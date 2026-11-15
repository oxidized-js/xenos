use crate::types::{RouteCallback, ServerState};
use crate::utils::handle_http_request;
use anyhow::Context;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::Request;
use hyper_util::rt::TokioIo;
use napi::bindgen_prelude::*;
use napi_derive::napi;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::RwLock;

#[napi]
pub struct Server {
    state: Arc<RwLock<ServerState>>,
}

#[napi]
impl Server {
	#[napi(constructor)]
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(ServerState {
                routers: HashMap::new(),
                static_mounts: Vec::new(),
            })),
        }
    }

    #[napi(ts_args_type = "method: string, pattern: string, handler: (req: OxideRequest) => Promise<OxideResponse>")]
    pub async fn route(&self, method: String, pattern: String, handler: RouteCallback) -> Result<()> {
        let mut state = self.state.write().await;

        let router = state.routers.entry(method.to_uppercase()).or_default();

        router
            .insert(pattern.clone(), Arc::new(handler))
            .with_context(|| format!("Invalid route pattern: {}", pattern))?;

        Ok(())
    }

    #[napi]
    /// Helper method for static file serving
    pub async fn serve_static(&self, url_prefix: String, dir_path: String) -> Result<()> {
        let mut state = self.state.write().await;
        let clean_prefix = url_prefix.trim_end_matches('/').to_string();
        state.static_mounts.push((clean_prefix, PathBuf::from(dir_path)));
        Ok(())
    }

    #[napi]
    pub async fn listen(&self, port: u16) -> Result<()> {
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = TcpListener::bind(addr)
            .await
	        .with_context(|| format!("Could not bind to {}:{}", addr, port))?;
            //.map_err(|e| Error::from_reason(format!("Failed to bind port {}: {}", port, e)))?;

        let state = Arc::clone(&self.state);

        // Spawn the accept loop onto Tokio's background worker pool so `listen()`
        // resolves immediately in TypeScript once the port is bound.
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };

                let io = TokioIo::new(stream);
                let state_for_conn = Arc::clone(&state);

                tokio::spawn(async move {
                    let service = service_fn(move |req: Request<hyper::body::Incoming>| handle_http_request(req, Arc::clone(&state_for_conn)));
                    let _ = http1::Builder::new().serve_connection(io, service).await;
                });
            }
        });
        Ok(())
    }
}
