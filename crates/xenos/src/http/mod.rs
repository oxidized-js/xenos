mod extract;
mod x_request;
mod x_response;

pub use extract::{FromXRequest, JsonBody, PathParam, QueryParams, State};
pub use x_request::{Extensions, ParamValue, Params, XRequest};
pub use x_response::{IntoXResponse, Json, Rejection, XResponse};

use std::future::Future;
use std::pin::Pin;

pub type BoxFuture = Pin<Box<dyn Future<Output = XResponse> + Send>>;
pub type ExtractFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, Rejection>> + Send + 'a>>;
pub type RouteCallback = Box<dyn Fn(XRequest) -> BoxFuture + Send + Sync>;
