use bytes::Bytes;
use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::header::HeaderValue;
use hyper::http::request::Parts;
use serde::Serialize;
use serde::de::DeserializeOwned;
use smallvec::SmallVec;
use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::ops::{Deref, Range};
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture = Pin<Box<dyn Future<Output = XResponse> + Send>>;
pub type ExtractFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, XResponse>> + Send + 'a>>;
pub type RouteCallback = Box<dyn Fn(XRequest) -> BoxFuture + Send + Sync>;
pub type Extensions = HashMap<TypeId, Arc<dyn Any + Send + Sync>>;

/// A single matched path parameter.
///
/// The name is interned for the lifetime of the process when the route is
/// registered, and the value is stored as a range into `XenosRequest::parts`
/// URI path so that matching does not allocate.
#[derive(Clone, Debug)]
pub struct ParamValue {
    name: &'static str,
    value: Range<usize>,
}

impl ParamValue {
    #[doc(hidden)]
    pub fn new(name: &'static str, value: Range<usize>) -> Self {
        Self { name, value }
    }

    #[inline]
    pub fn name(&self) -> &'static str {
        self.name
    }

    #[inline]
    pub fn value<'a>(&self, path: &'a str) -> Option<&'a str> {
        path.get(
            self.value
                .clone(),
        )
    }
}

/// Matched path parameters. Most routes have a handful of parameters, so the
/// common case stays on the stack.
pub type Params = SmallVec<[ParamValue; 4]>;

pub struct XRequest {
    pub parts: Parts,
    pub body: Option<Incoming>,
    pub max_body_bytes: usize,
    pub params: Params,
    pub extensions: Option<Arc<Extensions>>,
}

#[derive(Clone, Debug)]
pub struct XResponse {
    pub status: Option<u16>,
    pub body: Bytes,
    pub content_type: Option<HeaderValue>,
    pub headers: Option<Vec<(String, String)>>,
    pub cookies: Option<Vec<String>>,
}

impl XRequest {
    #[inline]
    pub fn method(&self) -> &str {
        self.parts
            .method
            .as_str()
    }

    #[inline]
    pub fn path(&self) -> &str {
        self.parts
            .uri
            .path()
    }

    #[inline]
    pub fn param(&self, name: &str) -> Option<&str> {
        let path = self
            .parts
            .uri
            .path();
        self.params
            .iter()
            .find(|param| param.name == name)
            .and_then(|param| param.value(path))
    }

    /// Materialize path parameters as owned `(name, value)` pairs.
    ///
    /// Useful for language bridges that need owned strings.
    pub fn param_pairs(&self) -> Vec<(String, String)> {
        let path = self
            .parts
            .uri
            .path();
        self.params
            .iter()
            .filter_map(|param| {
                param
                    .value(path)
                    .map(|value| {
                        (
                            param
                                .name
                                .to_string(),
                            value.to_string(),
                        )
                    })
            })
            .collect()
    }

    #[inline]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.parts
            .headers
            .get(name)
            .and_then(|v| {
                v.to_str()
                    .ok()
            })
    }

    pub fn query_param(&self, name: &str) -> Option<Cow<'_, str>> {
        let q = self
            .parts
            .uri
            .query()?;
        form_urlencoded::parse(q.as_bytes())
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    }

    pub async fn text(&mut self) -> Result<String, XResponse> {
        let bytes = self
            .bytes()
            .await?;
        String::from_utf8(bytes.to_vec()).map_err(|_| XResponse::text("Invalid UTF-8 body").status(400))
    }

    pub async fn bytes(&mut self) -> Result<Bytes, XResponse> {
        let incoming = self
            .body
            .take()
            .ok_or_else(|| XResponse::text("Request body already consumed").status(500))?;

        Limited::new(incoming, self.max_body_bytes)
            .collect()
            .await
            .map(|c| c.to_bytes())
            .map_err(|_| XResponse::text("Payload Too Large").status(413))
    }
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
    #[inline]
    pub fn text(body: impl Into<Bytes>) -> Self {
        Self {
            status: Some(200),
            body: body.into(),
            content_type: Some(HeaderValue::from_static("text/plain; charset=utf-8")),
            ..Default::default()
        }
    }

    #[inline]
    pub fn json(body: impl Into<Bytes>) -> Self {
        Self {
            status: Some(200),
            body: body.into(),
            content_type: Some(HeaderValue::from_static("application/json")),
            ..Default::default()
        }
    }

    #[inline]
    pub fn html(body: impl Into<Bytes>) -> Self {
        Self {
            status: Some(200),
            body: body.into(),
            content_type: Some(HeaderValue::from_static("text/html; charset=utf-8")),
            ..Default::default()
        }
    }

    pub fn status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }
}

impl<T> IntoXResponse for (u16, T)
where
    T: IntoXResponse,
{
    fn into_x_response(self) -> XResponse {
        self.1
            .into_x_response()
            .status(self.0)
    }
}

impl<T> IntoXResponse for (hyper::StatusCode, T)
where
    T: IntoXResponse,
{
    fn into_x_response(self) -> XResponse {
        self.1
            .into_x_response()
            .status(
                self.0
                    .as_u16(),
            )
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

pub trait FromXRequest: Sized {
    /// The future produced while extracting this value.
    ///
    /// Synchronous extractors (`PathParam`, `QueryParams`, `State`) use
    /// [`std::future::Ready`] so they do not heap-allocate or go through a
    /// dynamic dispatch on every request. Only body extractors need to box.
    type Future<'a>: Future<Output = Result<Self, XResponse>> + Send + 'a
    where
        Self: 'a;

    fn from_x_request(req: &mut XRequest, param_index: usize) -> Self::Future<'_>;
}

pub trait IntoXResponse {
    fn into_x_response(self) -> XResponse;
}

impl IntoXResponse for XResponse {
    fn into_x_response(self) -> XResponse {
        self
    }
}

impl<T, E> IntoXResponse for Result<T, E>
where
    T: IntoXResponse,
    E: IntoXResponse,
{
    fn into_x_response(self) -> XResponse {
        match self {
            Ok(ok) => ok.into_x_response(),
            Err(err) => err.into_x_response(),
        }
    }
}

pub struct Json<T>(pub T);
impl<T: Serialize> IntoXResponse for Json<T> {
    fn into_x_response(self) -> XResponse {
        match serde_json::to_vec(&self.0) {
            Ok(bytes) => XResponse::json(bytes),
            Err(_) => XResponse::text("JSON serialization failed").status(500),
        }
    }
}

pub struct JsonBody<T>(pub T);
impl<T: DeserializeOwned + Send + 'static> FromXRequest for JsonBody<T> {
    type Future<'a>
        = ExtractFuture<'a, Self>
    where
        Self: 'a;

    fn from_x_request(req: &mut XRequest, _: usize) -> Self::Future<'_> {
        Box::pin(async move {
            let bytes = req
                .bytes()
                .await?;
            serde_json::from_slice(&bytes)
                .map(JsonBody)
                .map_err(|e| XResponse::text(format!("Invalid JSON body: {e}")).status(400))
        })
    }
}

pub struct PathParam<T>(pub T);
impl<T: std::str::FromStr + Send + 'static> FromXRequest for PathParam<T> {
    type Future<'a>
        = std::future::Ready<Result<Self, XResponse>>
    where
        Self: 'a;

    fn from_x_request(req: &mut XRequest, idx: usize) -> Self::Future<'_> {
        let range = req
            .params
            .get(idx)
            .map(|param| {
                param
                    .value
                    .clone()
            });
        let res = range
            .ok_or_else(|| XResponse::text("Missing path parameter").status(400))
            .and_then(|range| {
                req.parts
                    .uri
                    .path()
                    .get(range)
                    .ok_or_else(|| XResponse::text("Invalid path parameter").status(400))
            })
            .and_then(|raw| {
                raw.parse::<T>()
                    .map(PathParam)
                    .map_err(|_| XResponse::text("Invalid path parameter").status(400))
            });
        std::future::ready(res)
    }
}

pub struct QueryParams<T>(pub T);
impl<T: DeserializeOwned + Send + 'static> FromXRequest for QueryParams<T> {
    type Future<'a>
        = std::future::Ready<Result<Self, XResponse>>
    where
        Self: 'a;

    fn from_x_request(req: &mut XRequest, _: usize) -> Self::Future<'_> {
        let res = match req
            .parts
            .uri
            .query()
        {
            Some(q) => serde_urlencoded::from_str::<T>(q)
                .map(QueryParams)
                .map_err(|e| XResponse::text(format!("Invalid query params: {e}")).status(400)),
            None => serde_urlencoded::from_str::<T>("")
                .map(QueryParams)
                .map_err(|e| XResponse::text(format!("Missing query params: {e}")).status(400)),
        };
        std::future::ready(res)
    }
}

pub struct State<T>(pub Arc<T>);
impl<T> Deref for State<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: Send + Sync + 'static> FromXRequest for State<T> {
    type Future<'a>
        = std::future::Ready<Result<Self, XResponse>>
    where
        Self: 'a;

    fn from_x_request(req: &mut XRequest, _: usize) -> Self::Future<'_> {
        let res = req
            .extensions
            .as_ref()
            .and_then(|ext| ext.get(&TypeId::of::<T>()))
            .and_then(|any| {
                Arc::clone(any)
                    .downcast::<T>()
                    .ok()
            })
            .map(State)
            .ok_or_else(|| {
                XResponse::text(format!(
                    "Missing server state for {}. Please ensure you called `server.manage(...)`",
                    std::any::type_name::<T>()
                ))
                .status(500)
            });
        std::future::ready(res)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::Request;
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context as TaskContext, Poll, Waker};

    fn request(path: &str) -> XRequest {
        let (parts, _) = Request::builder()
            .uri(path)
            .header("x-test", "Value")
            .body(())
            .expect("valid request")
            .into_parts();

        XRequest {
            parts,
            body: None,
            max_body_bytes: 1024,
            params: Params::new(),
            extensions: None,
        }
    }

    fn params_for(path: &str, values: &[(&'static str, &str)]) -> Params {
        let mut params = Params::new();
        for (name, value) in values {
            let start = path
                .find(value)
                .expect("test value is in path");
            params.push(ParamValue::new(name, start..start + value.len()));
        }
        params
    }

    fn poll_ready<F: Future>(future: F) -> F::Output {
        let waker = Waker::noop();
        let mut context = TaskContext::from_waker(waker);
        let mut future = pin!(future);
        match future
            .as_mut()
            .poll(&mut context)
        {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("synchronous extractor returned Pending"),
        }
    }

    fn body_text(response: XResponse) -> String {
        String::from_utf8(
            response
                .body
                .to_vec(),
        )
        .expect("response body is UTF-8")
    }

    #[test]
    fn response_constructors_set_content_types_and_status() {
        let default = XResponse::default();
        assert_eq!(default.status, Some(200));
        assert!(
            default
                .body
                .is_empty()
        );
        assert!(
            default
                .content_type
                .is_none()
        );
        assert!(
            default
                .headers
                .is_none()
        );
        assert!(
            default
                .cookies
                .is_none()
        );

        let text = XResponse::text("hello");
        assert_eq!(text.status, Some(200));
        assert_eq!(
            text.body
                .as_ref(),
            b"hello"
        );
        assert_eq!(
            text.content_type
                .as_ref()
                .and_then(|value| value
                    .to_str()
                    .ok()),
            Some("text/plain; charset=utf-8")
        );

        let json = XResponse::json(r#"{"ok":true}"#).status(201);
        assert_eq!(json.status, Some(201));
        assert_eq!(
            json.body
                .as_ref(),
            br#"{"ok":true}"#
        );
        assert_eq!(
            json.content_type
                .as_ref()
                .and_then(|value| value
                    .to_str()
                    .ok()),
            Some("application/json")
        );

        let html = XResponse::html("<h1>hi</h1>");
        assert_eq!(
            html.content_type
                .as_ref()
                .and_then(|value| value
                    .to_str()
                    .ok()),
            Some("text/html; charset=utf-8")
        );
    }

    #[test]
    fn into_core_response_delegates_to_ok_and_err() {
        let direct = XResponse::text("direct").status(204);
        assert_eq!(
            direct
                .clone()
                .into_x_response()
                .status,
            Some(204)
        );

        let ok: Result<XResponse, XResponse> = Ok(XResponse::text("ok"));
        assert_eq!(body_text(ok.into_x_response()), "ok");

        let err: Result<XResponse, XResponse> = Err(XResponse::text("bad").status(400));
        let err = err.into_x_response();
        assert_eq!(err.status, Some(400));
        assert_eq!(body_text(err), "bad");
    }

    #[test]
    fn json_response_serializes_and_reports_serialization_errors() {
        let json = Json(serde_json::json!({ "ok": true })).into_x_response();
        assert_eq!(json.status, Some(200));
        assert_eq!(body_text(json), r#"{"ok":true}"#);

        // JSON object keys must be strings, so this serializer must fail.
        let invalid = HashMap::from([((1u8, 2u8), 3u8)]);
        let response = Json(invalid).into_x_response();
        assert_eq!(response.status, Some(500));
        assert_eq!(body_text(response), "JSON serialization failed");
    }

    #[test]
    fn request_accessors_read_method_path_headers_and_query() {
        let req = request("/users/42?role=admin&tag=a+b&tag=second&encoded=hello%20world");

        assert_eq!(req.method(), "GET");
        assert_eq!(req.path(), "/users/42");
        assert_eq!(req.header("x-test"), Some("Value"));
        assert_eq!(req.header("X-Test"), Some("Value"));
        assert_eq!(req.header("missing"), None);

        assert_eq!(
            req.query_param("role")
                .as_deref(),
            Some("admin")
        );
        assert_eq!(
            req.query_param("tag")
                .as_deref(),
            Some("a b")
        );
        assert_eq!(
            req.query_param("encoded")
                .as_deref(),
            Some("hello world")
        );
        assert_eq!(req.query_param("missing"), None);
    }

    #[test]
    fn request_without_query_has_no_query_params() {
        let req = request("/users/42");
        assert_eq!(req.query_param("role"), None);
    }

    #[test]
    fn path_params_expose_names_values_and_owned_pairs() {
        let path = "/users/42/posts/7";
        let mut req = request(path);
        req.params = params_for(path, &[("id", "42"), ("post", "7")]);

        assert_eq!(req.param("id"), Some("42"));
        assert_eq!(req.param("post"), Some("7"));
        assert_eq!(req.param("missing"), None);
        assert_eq!(
            req.param_pairs(),
            vec![
                ("id".to_string(), "42".to_string()),
                ("post".to_string(), "7".to_string()),
            ]
        );

        assert_eq!(req.params[0].name(), "id");
        assert_eq!(req.params[0].value(path), Some("42"));
        assert_eq!(ParamValue::new("bad", 100..105).value(path), None);
    }

    #[test]
    fn path_param_extractor_parses_reports_missing_and_invalid() {
        let path = "/users/42";
        let mut req = request(path);
        req.params = params_for(path, &[("id", "42")]);

        let extracted = poll_ready(<PathParam<u64> as FromXRequest>::from_x_request(&mut req, 0))
            .expect("numeric path param extracts");
        assert_eq!(extracted.0, 42);

        let mut missing = request("/users/");
        let response = poll_ready(<PathParam<u64> as FromXRequest>::from_x_request(&mut missing, 0))
            .err()
            .expect("missing param is rejected");
        assert_eq!(response.status, Some(400));
        assert_eq!(body_text(response), "Missing path parameter");

        let path = "/users/not-a-number";
        let mut invalid = request(path);
        invalid.params = params_for(path, &[("id", "not-a-number")]);
        let response = poll_ready(<PathParam<u64> as FromXRequest>::from_x_request(&mut invalid, 0))
            .err()
            .expect("invalid param is rejected");
        assert_eq!(response.status, Some(400));
        assert_eq!(body_text(response), "Invalid path parameter");

        let path = "/users/42";
        let mut out_of_bounds = request(path);
        out_of_bounds
            .params
            .push(ParamValue::new("id", 100..105));
        let response = poll_ready(<PathParam<u64> as FromXRequest>::from_x_request(&mut out_of_bounds, 0))
            .err()
            .expect("out-of-bounds range is rejected");
        assert_eq!(response.status, Some(400));
        assert_eq!(body_text(response), "Invalid path parameter");
    }

    #[derive(Debug, Deserialize, PartialEq)]
    struct Search {
        q: String,
        page: Option<u32>,
    }

    #[derive(Debug, Deserialize, PartialEq)]
    struct OptionalSearch {
        page: Option<u32>,
    }

    #[test]
    fn query_params_extractor_deserializes_and_reports_errors() {
        let mut req = request("/search?q=rust&page=2");
        let extracted =
            poll_ready(<QueryParams<Search> as FromXRequest>::from_x_request(&mut req, 0)).expect("valid query params");
        assert_eq!(
            extracted.0,
            Search {
                q: "rust".to_string(),
                page: Some(2)
            }
        );

        let mut missing = request("/search");
        let response = poll_ready(<QueryParams<Search> as FromXRequest>::from_x_request(&mut missing, 0))
            .err()
            .expect("required query params are enforced");
        assert_eq!(response.status, Some(400));
        assert!(body_text(response).contains("Missing query params"));

        let mut invalid = request("/search?q=rust&page=not-a-number");
        let response = poll_ready(<QueryParams<Search> as FromXRequest>::from_x_request(&mut invalid, 0))
            .err()
            .expect("invalid query params are rejected");
        assert_eq!(response.status, Some(400));
        assert!(body_text(response).contains("Invalid query params"));

        let mut optional = request("/search");
        let extracted = poll_ready(<QueryParams<OptionalSearch> as FromXRequest>::from_x_request(
            &mut optional,
            0,
        ))
        .expect("optional fields may be absent");
        assert_eq!(extracted.0, OptionalSearch { page: None });
    }

    struct AppState(u64);

    #[test]
    fn state_extractor_returns_managed_state_and_reports_missing() {
        let mut extensions = Extensions::new();
        extensions.insert(TypeId::of::<AppState>(), Arc::new(AppState(7)));
        let mut req = request("/");
        req.extensions = Some(Arc::new(extensions));

        let extracted =
            poll_ready(<State<AppState> as FromXRequest>::from_x_request(&mut req, 0)).expect("managed state extracts");
        assert_eq!(
            extracted
                .0
                .0,
            7
        );

        let mut missing = request("/");
        let response = poll_ready(<State<AppState> as FromXRequest>::from_x_request(&mut missing, 0))
            .err()
            .expect("missing state is rejected");
        assert_eq!(response.status, Some(500));
        assert!(body_text(response).contains("Missing server state for"));
    }
}
