use std::borrow::Cow;

use bytes::Bytes;
use http::HeaderValue;
use serde::Serialize;

#[derive(Clone, Debug)]

pub struct Response {
    pub status: Option<u16>,
    pub body: Bytes,
    pub content_type: Option<HeaderValue>,
    pub headers: Option<Vec<(String, String)>>,
    pub cookies: Option<Vec<String>>,
}

impl Default for Response {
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

impl Response {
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

    pub fn json<T: Serialize>(data: T) -> Self {
        let body = sonic_rs::to_vec(&data).unwrap_or_default();
        Self {
            body: Bytes::from(body),
            content_type: Some(HeaderValue::from_static("application/json")),
            ..Default::default()
        }
    }

    pub fn status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    pub fn header(mut self, key: impl Into<String>, val: impl Into<String>) -> Self {
        let key = key.into();

        let val = val.into();

        if key.eq_ignore_ascii_case("content-type") {
            if let Ok(hv) = HeaderValue::from_str(&val) {
                self.content_type = Some(hv);
                return self;
            }
        }

        self.headers
            .get_or_insert_with(Vec::new)
            .push((key, val));

        self
    }

    pub fn cookie(mut self, cookie: impl Into<String>) -> Self {
        self.cookies
            .get_or_insert_with(Vec::new)
            .push(cookie.into());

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
        Self {
            status,
            message: message.into(),
        }
    }
}

impl From<Rejection> for Response {
    fn from(r: Rejection) -> Self {
        let body = match r.message {
            Cow::Borrowed(s) => Bytes::from_static(s.as_bytes()),
            Cow::Owned(s) => Bytes::from(s),
        };

        Response::text(body).status(r.status)
    }
}

impl From<&'static str> for Response {
    fn from(s: &'static str) -> Self {
        Response::text(s)
    }
}

impl From<String> for Response {
    fn from(s: String) -> Self {
        Response::text(s)
    }
}

pub struct Json<T>(pub T);

impl<T: Serialize> From<Json<T>> for Response {
    fn from(j: Json<T>) -> Self {
        Response::json(j.0)
    }
}

impl<T: Into<Response>, E: Into<Response>> From<Result<T, E>> for Response {
    fn from(res: Result<T, E>) -> Self {
        match res {
            Ok(v) => v.into(),
            Err(e) => e.into(),
        }
    }
}

impl<T: Into<Response>> From<(u16, T)> for Response {
    fn from((status, response): (u16, T)) -> Self {
        response.into().status(status)
    }
}
