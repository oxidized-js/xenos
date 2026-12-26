use bytes::Bytes;
use hyper::header::HeaderValue;
use serde::Serialize;
use std::borrow::Cow;

#[derive(Clone, Debug)]
pub struct XResponse {
	pub status: Option<u16>,
	pub body: Bytes,
	pub content_type: Option<HeaderValue>,
	pub headers: Option<Vec<(String, String)>>,
	pub cookies: Option<Vec<String>>,
}

impl Default for XResponse {
	fn default() -> Self {
		Self {
			status: Some(200),
			body: Bytes::new(),
			content_type: None,
			headers: None,
			cookies: None,
		}
	}
}

impl XResponse {
	pub fn text(body: impl Into<Bytes>) -> Self {
		Self {
			body: body.into(),
			content_type: Some(HeaderValue::from_static("text/plain; charset=utf-8")),
			..Default::default()
		}
	}

	pub fn html(body: impl Into<Bytes>) -> Self {
		Self {
			body: body.into(),
			content_type: Some(HeaderValue::from_static("text/html; charset=utf-8")),
			..Default::default()
		}
	}

	pub fn json<T: Serialize>(value: T) -> Self {
		match serde_json::to_vec(&value) {
			Ok(bytes) => Self {
				body: Bytes::from(bytes),
				content_type: Some(HeaderValue::from_static("application/json")),
				..Default::default()
			},
			Err(e) => Rejection::new(500, format!("JSON serialization error: {e}")).into_x_response(),
		}
	}

	pub fn json_raw(body: impl Into<Bytes>) -> Self {
		Self {
			body: body.into(),
			content_type: Some(HeaderValue::from_static("application/json")),
			..Default::default()
		}
	}

	pub fn status(mut self, status: u16) -> Self {
		self.status = Some(status);
		self
	}

	pub fn header(mut self, key: impl Into<String>, val: impl Into<String>) -> Self {
		self.headers.get_or_insert_with(Vec::new).push((key.into(), val.into()));
		self
	}

	pub fn cookie(mut self, cookie: impl Into<String>) -> Self {
		self.cookies.get_or_insert_with(Vec::new).push(cookie.into());
		self
	}
}

#[derive(Clone, Debug)]
pub struct Rejection {
	pub status: u16,
	pub message: Cow<'static, str>,
}

impl Rejection {
	pub fn new(status: u16, message: impl Into<Cow<'static, str>>) -> Self {
		Self { status, message: message.into() }
	}
}

pub trait IntoXResponse {
	fn into_x_response(self) -> XResponse;
}

impl IntoXResponse for XResponse {
	fn into_x_response(self) -> XResponse {
		self
	}
}

impl IntoXResponse for Rejection {
	fn into_x_response(self) -> XResponse {
		let body = match self.message {
			Cow::Borrowed(s) => Bytes::from_static(s.as_bytes()),
			Cow::Owned(s) => Bytes::from(s),
		};
		XResponse::text(body).status(self.status)
	}
}

impl IntoXResponse for &'static str {
	fn into_x_response(self) -> XResponse {
		XResponse::text(self)
	}
}

impl IntoXResponse for String {
	fn into_x_response(self) -> XResponse {
		XResponse::text(self)
	}
}

impl<T: IntoXResponse, E: IntoXResponse> IntoXResponse for Result<T, E> {
	fn into_x_response(self) -> XResponse {
		match self {
			Ok(v) => v.into_x_response(),
			Err(e) => e.into_x_response(),
		}
	}
}

impl<T: IntoXResponse> IntoXResponse for (u16, T) {
	fn into_x_response(self) -> XResponse {
		self.1.into_x_response().status(self.0)
	}
}

pub struct Json<T>(pub T);

impl<T: Serialize> IntoXResponse for Json<T> {
	fn into_x_response(self) -> XResponse {
		XResponse::json(&self.0)
	}
}
