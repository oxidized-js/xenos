use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use bytes::Bytes;
use http::header::{HeaderName, HeaderValue};
use http::{HeaderMap, Method, Uri};

use super::Rejection;

pub type Extensions = HashMap<TypeId, Arc<dyn Any + Send + Sync>>;

#[derive(Clone, Debug)]
pub struct ParamValue {
    pub name: &'static str,
    pub range: Range<usize>,
}

impl ParamValue {
    pub fn new(name: &'static str, range: Range<usize>) -> Self {
        Self { name, range }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Params {
    entries: Vec<ParamValue>,
}

impl Params {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn push(&mut self, value: ParamValue) {
        self.entries
            .push(value);
    }

    pub fn get(&self, index: usize) -> Option<&ParamValue> {
        self.entries
            .get(index)
    }

    pub fn get_by_name(&self, name: &str) -> Option<&ParamValue> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
    }
}

#[derive(Default)]
pub struct Request {
    pub method: Method,
    pub uri: Uri,
    pub raw_headers: Bytes,
    pub headers_cache: OnceLock<HeaderMap>,
    pub body: Bytes,
    pub max_body_bytes: usize,
    pub params: Params,
    pub extensions: Option<Arc<Extensions>>,
}

impl Request {
    /// Lazily parses HTTP headers on first access (zero cost on routes that don't read headers).
    pub fn headers(&self) -> &HeaderMap {
        self.headers_cache
            .get_or_init(|| {
                let mut map = HeaderMap::new();

                if self
                    .raw_headers
                    .is_empty()
                {
                    return map;
                }

                let mut raw = [httparse::EMPTY_HEADER; 64];

                let mut req = httparse::Request::new(&mut raw);

                if req
                    .parse(&self.raw_headers)
                    .is_ok()
                {
                    for h in req
                        .headers
                        .iter()
                    {
                        if let (Ok(name), Ok(val)) = (
                            HeaderName::from_bytes(
                                h.name
                                    .as_bytes(),
                            ),
                            HeaderValue::from_bytes(h.value),
                        ) {
                            map.append(name, val);
                        }
                    }
                }
                map
            })
    }

    pub fn param(&self, index: usize) -> Option<&str> {
        let entry = self
            .params
            .get(index)?;

        self.uri
            .path()
            .get(
                entry
                    .range
                    .clone(),
            )
    }

    pub fn param_by_name(&self, name: &str) -> Option<&str> {
        let entry = self
            .params
            .get_by_name(name)?;

        self.uri
            .path()
            .get(
                entry
                    .range
                    .clone(),
            )
    }

    pub async fn bytes(&mut self) -> Result<Bytes, Rejection> {
        if self
            .body
            .len()
            > self.max_body_bytes
        {
            return Err(Rejection::new(413, "Payload Too Large"));
        }

        Ok(self
            .body
            .clone())
    }
}
