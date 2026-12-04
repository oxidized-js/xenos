use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::Arc;
use bytes::Bytes;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub type BoxFuture = Pin<Box<dyn Future<Output = CoreResponse> + Send>>;
pub type RouteCallback = Box<dyn Fn(CoreRequest) -> BoxFuture + Send + Sync>;
pub type Extensions = HashMap<TypeId, Arc<dyn Any + Send + Sync>>;

#[derive(Clone, Debug)]
pub struct CoreRequest {
    pub method: String,
    pub path: String,
    pub params: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
	pub extensions: Option<Arc<Extensions>>
}

#[derive(Clone, Debug)]
pub struct CoreResponse {
	pub status: Option<u16>,
	pub body: Bytes,
	pub content_type: Option<String>,
	pub headers: Option<Vec<(String, String)>>,
	pub cookies: Option<Vec<String>>,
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

    pub fn text(&self) -> Result<&str, std::str::Utf8Error> {
        std::str::from_utf8(&self.body)
    }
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

pub trait FromCoreRequest: Sized {
	fn from_core_request(req: &CoreRequest, param_index: usize) -> Result<Self, CoreResponse>;
}

pub trait IntoCoreResponse {
    fn into_core_response(self) -> CoreResponse;
}

impl IntoCoreResponse for CoreResponse {
    fn into_core_response(self) -> CoreResponse {
        self
    }
}

impl<T, E> IntoCoreResponse for Result<T, E>
where
    T: IntoCoreResponse,
    E: IntoCoreResponse,
{
	fn into_core_response(self) -> CoreResponse {
		match self {
			Ok(ok) => ok.into_core_response(),
			Err(err) => err.into_core_response()
		}
	}
}


pub struct Json<T>(pub T);
impl<T: Serialize> IntoCoreResponse for Json<T> {
	fn into_core_response(self) -> CoreResponse {
		match serde_json::to_vec(&self.0) {
			Ok(bytes ) => CoreResponse::json(bytes),
			Err(_) => CoreResponse::text("JSON serialization failed").status(500)
		}
	}
}

pub struct JsonBody<T>(pub T);

impl<T: DeserializeOwned> FromCoreRequest for JsonBody<T> {
	fn from_core_request(req: &CoreRequest, _: usize) -> Result<Self, CoreResponse> {
		serde_json::from_slice(&req.body)
			.map(JsonBody)
			.map_err(|e| CoreResponse::text(format!("Invalid JSON body: {e}")).status(400))
	}
}

pub struct PathParam<T>(pub T);
impl<T: std::str::FromStr> FromCoreRequest for PathParam<T> {
	fn from_core_request(req: &CoreRequest, idx: usize) -> Result<Self, CoreResponse> {
		let (_, raw) = req.params.get(idx).ok_or_else(|| CoreResponse::text("Missing path parameter").status(400))?;
		raw.parse::<T>().map(PathParam).map_err(|_| CoreResponse::text("Invalid path parameter").status(400))
	}
}

pub struct QueryParams<T>(pub T);
impl<T: DeserializeOwned> FromCoreRequest for QueryParams<T> {
	fn from_core_request(req: &CoreRequest, _: usize) -> Result<Self, CoreResponse> {
		let encoded = serde_urlencoded::to_string(&req.query)
			.map_err(|e| CoreResponse::text(format!("Invalid query encoding: {e}")).status(400))?;

		serde_urlencoded::from_str(&encoded)
			.map(QueryParams)
			.map_err(|e| CoreResponse::text(format!("Invalid query params: {e}")).status(400))
	}
}


pub struct State<T>(pub Arc<T>);
impl<T> Deref for State<T> {
	type Target = T;
	fn deref(&self) -> &Self::Target {
		&self.0
	}
}

impl <T: Send + Sync + 'static> FromCoreRequest for State<T> {
	fn from_core_request(req: &CoreRequest, _: usize) -> Result<Self, CoreResponse> {
		req.extensions
			.as_ref()
			.and_then(|ext | ext.get(&TypeId::of::<T>()))
			.and_then(|any| Arc::clone(any).downcast::<T>().ok())
			.map(State)
			.ok_or_else(|| {
				CoreResponse::text(format!(
					"Missing server state for {}. Please ensure you called `sever.manage(...)`",
					std::any::type_name::<T>()
				))
					.status(500)
			})
	}
}