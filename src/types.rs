use matchit::Router;
use napi::bindgen_prelude::{Buffer, Promise};
use napi::threadsafe_function::ThreadsafeFunction;
use napi::Status;
use napi_derive::napi;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[napi(string_enum)]
pub enum HttpMethods {
	GET,
	POST,
	PUT,
	DELETE,
	PATCH
}

#[napi(object)]
/// Generates TypeScript interface
pub struct OxideRequest {
    /// Http methods (e.g) `GET`, `POST`, `PUT`, `DELETE`, `PATCH`
    pub method: String,
    /// http://myapi/path
    pub path: String,
    /// Decoded params (e.g) `:id`
    pub params: HashMap<String, String>,
    /// Decoded query params (e.g) `?page=2 `-> `{page: "2"}`
    pub query: HashMap<String, String>,
    /// Raw bytes, zero JSON overhead until TS asks for it
    pub body: Buffer,
    /// Lowercase HTTP request headers, e.g. { "authorization": "Bearer ..." }
    pub headers: HashMap<String, String>,
}

#[napi(object)]
pub struct OxideResponse {
    /// Http status code (e.g) `200`, `404`
    pub status: u16,
    /// Http body
    pub body: Buffer,
    /// (e.g) `{"Content-Type": "application/json"}`
    pub content_type: Option<String>,
    /// Optional custom response headers returned from TypeScript
    pub headers: Option<HashMap<String, String>>,
}

/// Type alias for JS route handler: Takes a `OxideRequest`, returns a `Promise<OxideResponse>`.
///
/// `OxideRequest:` Input sent to JS
///
/// `Promise<OxideResponse>:` Input sent to JS
///
/// `Promise<OxideResponse>:` Return value expected from JS
///
/// `OxideRequest:` Internal payload type
///
/// `Status:` Error status type
///
/// `false:` do not pass `Error` as 1st arg to JS callback
pub type RouteCallback = ThreadsafeFunction<OxideRequest, Promise<OxideResponse>, OxideRequest, Status, false>;

pub struct ServerState {
    pub routers: HashMap<String, Router<Arc<RouteCallback>>>,
    /// Static mount paths for `serve_static`
    pub static_mounts: Vec<(String, PathBuf)>,
}
