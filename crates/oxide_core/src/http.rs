use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use bytes::Bytes;

pub type BoxFuture = Pin<Box<dyn Future<Output = CoreResponse> + Send>>;
pub type RouteCallback = Box<dyn Fn(CoreRequest) -> BoxFuture + Send + Sync>;

#[derive(Clone, Debug)]
pub struct CoreRequest {
    pub method: String,
    pub path: String,
    pub params: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
}

impl CoreRequest {
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn query_param(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> std::result::Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&self.body)
    }
}

#[derive(Clone, Debug)]
pub struct CoreResponse {
    pub status: Option<u16>,
    pub body: Bytes,
    pub content_type: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub cookies: Option<Vec<String>>,
}

impl Default for CoreResponse {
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

impl CoreResponse {
    pub fn text(body: impl Into<Bytes>) -> Self {
        Self {
            status: Some(200),
            body: body.into(),
            content_type: Some("text/plain; charset=utf-8".to_string()),
            ..Default::default()
        }
    }

    pub fn json(body: impl Into<Bytes>) -> Self {
        Self {
            status: Some(200),
            body: body.into(),
            content_type: Some("application/json".to_string()),
            ..Default::default()
        }
    }

    pub fn html(body: impl Into<Bytes>) -> Self {
        Self {
            status: Some(200),
            body: body.into(),
            content_type: Some("text/html; charset=utf-8".to_string()),
            ..Default::default()
        }
    }

    pub fn status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }
}
