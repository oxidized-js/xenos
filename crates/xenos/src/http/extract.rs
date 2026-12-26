use serde::de::DeserializeOwned;
use std::any::TypeId;
use std::future::{Future, Ready, ready};
use std::str::FromStr;

use super::{ExtractFuture, Rejection, XRequest};

pub trait FromXRequest: Sized {
	type Future<'a>: Future<Output = Result<Self, Rejection>> + Send + 'a;
	fn from_x_request(req: &mut XRequest, index: usize) -> Self::Future<'_>;
}

pub struct JsonBody<T>(pub T);

impl<T: DeserializeOwned + Send + 'static> FromXRequest for JsonBody<T> {
	type Future<'a> = ExtractFuture<'a, Self>;

	fn from_x_request(req: &mut XRequest, _index: usize) -> Self::Future<'_> {
		Box::pin(async move {
			let bytes = req.bytes().await?;
			let val = serde_json::from_slice(&bytes)
				.map_err(|e| Rejection::new(400, format!("Invalid JSON body: {e}")))?;
			Ok(JsonBody(val))
		})
	}
}

pub struct PathParam<T>(pub T);

impl<T: FromStr + Send + 'static> FromXRequest for PathParam<T> {
	type Future<'a> = Ready<Result<Self, Rejection>>;

	fn from_x_request(req: &mut XRequest, index: usize) -> Self::Future<'_> {
		let res = match req.param(index) {
			Some(raw) => raw
				.parse::<T>()
				.map(PathParam)
				.map_err(|_| Rejection::new(400, "Invalid path parameter")),
			None => Err(Rejection::new(400, "Missing path parameter")),
		};
		ready(res)
	}
}

pub struct QueryParams<T>(pub T);

impl<T: DeserializeOwned + Send + 'static> FromXRequest for QueryParams<T> {
	type Future<'a> = Ready<Result<Self, Rejection>>;

	fn from_x_request(req: &mut XRequest, _index: usize) -> Self::Future<'_> {
		let query = req.parts.uri.query().unwrap_or("");
		let res = serde_urlencoded::from_str::<T>(query)
			.map(QueryParams)
			.map_err(|e| Rejection::new(400, format!("Invalid query parameters: {e}")));
		ready(res)
	}
}

pub struct State<T>(pub T);

impl<T: Clone + Send + Sync + 'static> FromXRequest for State<T> {
	type Future<'a> = Ready<Result<Self, Rejection>>;

	fn from_x_request(req: &mut XRequest, _index: usize) -> Self::Future<'_> {
		let res = req
			.extensions
			.as_ref()
			.and_then(|ext| ext.get(&TypeId::of::<T>()))
			.and_then(|val| val.downcast_ref::<T>())
			.cloned()
			.map(State)
			.ok_or_else(|| Rejection::new(500, "Missing application state"));
		ready(res)
	}
}
