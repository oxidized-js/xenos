use anyhow::Result;
use bytes::Bytes;
use http_body_util::Full;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use std::convert::Infallible;
use std::net::{Ipv6Addr, SocketAddr};
use tokio::net::TcpListener;

async fn handle_request(_req: Request<hyper::body::Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
	Ok(Response::builder()
		.status(StatusCode::OK)
		.header("content-type", "text/plain")
		.body(Full::new(Bytes::from_static(b"Hi")))
		.unwrap())
}

#[tokio::main]
async fn main() -> Result<()> {
	// Dual-stack bind: accepts both IPv6 (localhost / ::1) and IPv4 (127.0.0.1)
	let addr = SocketAddr::from((Ipv6Addr::UNSPECIFIED, 8000));
	let listener = TcpListener::bind(addr).await?;

	println!("Pure Rust Hyper server listening on http://localhost:8000");

	loop {
		let Ok((stream, _)) = listener.accept().await else {
			continue;
		};

		// Disable Nagle's algorithm for lower tail latency on small responses
		let _ = stream.set_nodelay(true);
		let io = TokioIo::new(stream);

		tokio::spawn(async move {
			let service = service_fn(handle_request);
			let _ = http1::Builder::new().serve_connection(io, service).await;
		});
	}
}
