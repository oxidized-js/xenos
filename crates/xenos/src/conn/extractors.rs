use std::any::TypeId;
use std::str::FromStr;

use serde::de::DeserializeOwned;

use super::{Rejection, Request};

pub struct JsonBody<T>(pub T);

impl<T: DeserializeOwned> JsonBody<T> {
    pub async fn extract(req: &Request) -> Result<Self, Rejection> {
        sonic_rs::from_slice::<T>(&req.body)
            .map(JsonBody)
            .map_err(|e| Rejection::new(400, format!("Invalid JSON body: {e}")))
    }
}

pub struct PathParam<T>(pub T);

impl<T: FromStr> PathParam<T> {
    pub fn extract(req: &Request, index: usize) -> Result<Self, Rejection> {
        let raw = req
            .param(index)
            .ok_or_else(|| Rejection::new(400, "Missing path parameter"))?;

        raw.parse::<T>()
            .map(PathParam)
            .map_err(|_| Rejection::new(400, "Invalid path parameter"))
    }
}

pub struct QueryParams<T>(pub T);

impl<T: DeserializeOwned> QueryParams<T> {
    pub fn extract(req: &Request) -> Result<Self, Rejection> {
        let query = req
            .uri
            .query()
            .unwrap_or("");

        serde_urlencoded::from_str::<T>(query)
            .map(QueryParams)
            .map_err(|e| Rejection::new(400, format!("Invalid query parameters: {e}")))
    }
}

pub struct State<T>(pub T);
impl<T: Clone + Send + Sync + 'static> State<T> {
    pub fn extract(req: &Request) -> Result<Self, Rejection> {
        req.extensions
            .as_ref()
            .and_then(|ext| ext.get(&TypeId::of::<T>()))
            .and_then(|val| val.downcast_ref::<T>())
            .cloned()
            .map(State)
            .ok_or_else(|| Rejection::new(500, "Missing application state"))
    }
}
