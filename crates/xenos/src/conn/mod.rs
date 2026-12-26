use std::fmt::Write;

mod extractors;
mod request;
mod response;

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::str::FromStr;

use allspark::MioIo;
use bytes::{BufMut, Bytes, BytesMut};
pub use extractors::{JsonBody, PathParam, QueryParams, State};
use http::{Method, StatusCode, Uri};
pub use request::{Extensions, ParamValue, Params, Request};
pub use response::{Json, Rejection, Response};

pub type BoxFuture = Pin<Box<dyn Future<Output = Response> + Send>>;

pub type RouteCallback = Box<dyn Fn(Request) -> BoxFuture + Send + Sync>;

const MAX_HEADERS: usize = 64;

const READ_CHUNK: usize = 4 * 1024;

pub enum ConnStream {
	Plain(MioIo),
	#[cfg(feature = "tls")]
	Tls(allspark::tls::RtlsStream),
}

impl ConnStream {
	async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		match self {
			Self::Plain(io) => {
				io.read(buf)
				  .await
			}
			#[cfg(feature = "tls")]
			Self::Tls(tls) => {
				tls.read(buf)
				   .await
			}
		}
	}

	async fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
		match self {
			Self::Plain(io) => {
				io.write_all(buf)
				  .await
			}
			#[cfg(feature = "tls")]
			Self::Tls(tls) => {
				tls.write_all(buf)
				   .await
			}
		}
	}
}

pub async fn serve_http1_connection<F, Fut>(
	mut stream: ConnStream,
	max_body_bytes: usize,
	dispatch: F,
) -> io::Result<()>
where
	F: Fn(Method, Uri, Bytes, Bytes) -> Fut,
	Fut: Future<Output = Response>,
{
	let mut read_buf = BytesMut::with_capacity(4 * 1024);

	let mut write_buf = BytesMut::with_capacity(4 * 1024);

	loop {
		loop {
			let Some((header_len, method, uri, content_len, keep_alive)) = parse_head(&read_buf)?
			else {
				break;
			};

			if content_len > max_body_bytes {
				let err = Response::text("Payload Too Large").status(413);

				encode_response(&mut write_buf, err, false);

				stream
					.write_all(&write_buf)
					.await?;

				return Ok(());
			}

			if read_buf.len() < header_len + content_len {
				break;
			}

			let raw_headers = read_buf
				.split_to(header_len)
				.freeze();

			let body = if content_len > 0 {
				read_buf
					.split_to(content_len)
					.freeze()
			}
			else {
				Bytes::new()
			};

			let resp = dispatch(method, uri, raw_headers, body).await;

			encode_response(&mut write_buf, resp, keep_alive);

			if !keep_alive {
				stream.write_all(&write_buf).await?;
				return Ok(());
			}

			if write_buf.len() >= 32 * 1024 {
				stream
					.write_all(&write_buf)
					.await?;

				write_buf.clear();
			}
		}

		if !write_buf.is_empty() {
			stream
				.write_all(&write_buf)
				.await?;

			write_buf.clear();
		}

		read_buf.reserve(READ_CHUNK);

		let mut tmp = [0u8; READ_CHUNK];

		let n = stream
			.read(&mut tmp)
			.await?;

		if n == 0 {
			return Ok(());
		}

		read_buf.put_slice(&tmp[..n]);
	}
}

fn parse_head(read_buf: &[u8]) -> io::Result<Option<(usize, Method, Uri, usize, bool)>> {
	if read_buf.is_empty() {
		return Ok(None);
	}

	let mut raw_headers = [httparse::EMPTY_HEADER; MAX_HEADERS];

	let mut req = httparse::Request::new(&mut raw_headers);

	match req.parse(read_buf) {
		Ok(httparse::Status::Complete(len)) => {
			let method = req
				.method
				.and_then(|m| Method::from_bytes(m.as_bytes()).ok())
				.unwrap_or(Method::GET);

			let uri = req
				.path
				.and_then(|p| Uri::from_str(p).ok())
				.unwrap_or_else(|| Uri::from_static("/"));

			let minor = req
				.version
				.unwrap_or(1);

			let mut content_len = 0usize;

			let mut conn_close = minor == 0;

			for h in req
				.headers
				.iter()
			{
				if h.name
				    .eq_ignore_ascii_case("content-length")
				{
					if let Ok(s) = std::str::from_utf8(h.value) {
						content_len = s
							.trim()
							.parse()
							.unwrap_or(0);
					}
				}
				else if h
					.name
					.eq_ignore_ascii_case("connection")
				{
					if h.value
					    .eq_ignore_ascii_case(b"close")
					{
						conn_close = true;
					}
					else if h
						.value
						.eq_ignore_ascii_case(b"keep-alive")
					{
						conn_close = false;
					}
				}
			}

			Ok(Some((len, method, uri, content_len, !conn_close)))
		}
		Ok(httparse::Status::Partial) => Ok(None),
		Err(_) => Err(io::Error::new(
			io::ErrorKind::InvalidData,
			"malformed HTTP request",
		)),
	}
}

fn encode_response(out: &mut BytesMut, resp: Response, keep_alive: bool) {
	let status = resp
		.status
		.and_then(|s| StatusCode::from_u16(s).ok())
		.unwrap_or(StatusCode::OK);

	if status == StatusCode::OK && keep_alive {
		out.put_slice(b"HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nContent-Length: ");
	}
	else {
		let reason = status
			.canonical_reason()
			.unwrap_or("OK");

		let conn = if keep_alive { "keep-alive" } else { "close" };

		let _ = write!(
			out,
			"HTTP/1.1 {} {}\r\nConnection: {}\r\nContent-Length: ",
			status.as_u16(),
			reason,
			conn
		);
	}

	let _ = write!(
		out,
		"{}\r\nContent-Type: ",
		resp.body
		    .len()
	);

	let ct = resp
		.content_type
		.as_ref()
		.map(|v| v.as_bytes())
		.unwrap_or(b"text/plain; charset=utf-8");

	out.put_slice(ct);

	out.put_slice(b"\r\n");

	if let Some(headers) = &resp.headers {
		for (k, v) in headers {
			out.put_slice(k.as_bytes());

			out.put_slice(b": ");

			out.put_slice(v.as_bytes());

			out.put_slice(b"\r\n");
		}
	}

	if let Some(cookies) = &resp.cookies {
		for cookie in cookies {
			out.put_slice(b"Set-Cookie: ");

			out.put_slice(cookie.as_bytes());

			out.put_slice(b"\r\n");
		}
	}

	out.put_slice(b"\r\n");

	if !resp
		.body
		.is_empty()
	{
		out.put_slice(&resp.body);
	}
}
