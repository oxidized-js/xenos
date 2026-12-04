#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

extern crate self as oxide_core;

mod http;
mod server;
mod static_files;

pub use http::{
	BoxFuture, 
	CoreRequest, 
	CoreResponse, 
	FromCoreRequest, 
	IntoCoreResponse, 
	RouteCallback, 
	Json, 
	JsonBody, 
	PathParam, 
	QueryParams,
	State
};
pub use server::CoreServer;
pub use inventory;
pub use oxide_macros::{get, post, ApiError};
pub use crate::server::RegisteredRoute;


#[derive(Debug)]
pub enum OxideError {
	InvalidRoute {
		pattern: String,
		source: matchit::InsertError,
	},
	Io(std::io::Error),
}

impl std::fmt::Display for OxideError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::InvalidRoute { pattern, source } => {
				write!(f, "Invalid route pattern `{pattern}`: {source}")
			}
			Self::Io(err) => write!(f, "{err}"),
		}
	}
}

impl std::error::Error for OxideError {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::InvalidRoute { source, .. } => Some(source),
			Self::Io(err) => Some(err),
		}
	}
}

impl From<std::io::Error> for OxideError {
	fn from(err: std::io::Error) -> Self {
		Self::Io(err)
	}
}

pub type Result<T> = std::result::Result<T, OxideError>;
