use bytes::Bytes;
use http::request::Parts;
use hyper::body::Incoming;
use smallvec::SmallVec;
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use super::Rejection;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamValue {
	pub name: &'static str,
	pub range: Range<usize>,
}

impl ParamValue {
	pub fn new(name: &'static str, range: Range<usize>) -> Self {
		Self { name, range }
	}

	pub fn value<'a>(&self, path: &'a str) -> Option<&'a str> {
		path.get(self.range.clone())
	}
}

pub type Params = SmallVec<[ParamValue; 4]>;
pub type Extensions = HashMap<TypeId, Arc<dyn Any + Send + Sync>>;

pub struct XRequest {
	pub parts: Parts,
	pub body: Option<Incoming>,
	pub max_body_bytes: usize,
	pub params: Params,
	pub extensions: Option<Arc<Extensions>>,
}

impl XRequest {
	pub fn param(&self, index: usize) -> Option<&str> {
		self.params.get(index)?.value(self.parts.uri.path())
	}

	pub fn param_by_name(&self, name: &str) -> Option<&str> {
		self.params
		    .iter()
		    .find(|p| p.name == name)?
			.value(self.parts.uri.path())
	}

	pub async fn bytes(&mut self) -> Result<Bytes, Rejection> {
		use http_body_util::BodyExt;

		let Some(body) = self.body.take() else {
			return Ok(Bytes::new());
		};

		let collected = body
			.collect()
			.await
			.map_err(|e| Rejection::new(400, format!("Failed to read body: {e}")))?;

		let bytes = collected.to_bytes();
		if bytes.len() > self.max_body_bytes {
			return Err(Rejection::new(413, "Payload too large"));
		}

		Ok(bytes)
	}

	pub async fn text(&mut self) -> Result<String, Rejection> {
		let bytes = self.bytes().await?;
		String::from_utf8(bytes.to_vec())
			.map_err(|e| Rejection::new(400, format!("Invalid UTF-8 body: {e}")))
	}
}
