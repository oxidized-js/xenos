extern crate self as xenos;

mod http;
#[cfg(feature = "tower")]
pub mod middleware;
mod server;
mod static_files;

pub use http::{
    BoxFuture, FromXRequest, IntoXResponse, Json, JsonBody, ParamValue, Params, PathParam, QueryParams, RouteCallback,
    State, XRequest, XResponse,
};
pub use server::XenosServer;

pub use inventory;

pub use crate::server::RegisteredRoute;

pub use xenos_macros::{ApiError, Error, delete, get, patch, post, put};

//#[cfg(feature = "api-error")]
//pub use xenos_macros::ApiError;

#[cfg(feature = "open-api")]
mod docs;

#[cfg(feature = "tls")]
pub mod tls;

#[cfg(feature = "open-api")]
pub use utoipa;

#[cfg(not(test))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Test-only counting allocator so hot paths can assert they stay allocation
/// free. Everywhere else, the server uses mimalloc.
#[cfg(test)]
mod test_alloc {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    // Count per-thread so parallel tests (e.g. the static-file tests) do not
    // pollute another test's measurement. The `const` initializer keeps this
    // usable from inside the allocator without triggering a lazy init.
    thread_local! {
        static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    }

    pub fn allocations() -> usize {
        ALLOCATIONS.with(Cell::get)
    }

    #[inline]
    fn record() {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    }

    pub struct CountingAllocator;

    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            record();
            // Unsafe required to interact with C SYSCALLS
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            record();
            // Unsafe required to interact with C SYSCALLS
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            record();
            // Unsafe required to interact with C SYSCALLS
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;
}

#[derive(Debug)]
pub enum XenosError {
    InvalidRoute {
        pattern: String,
        source: matchit::InsertError,
    },
    Io(std::io::Error),
}

impl std::fmt::Display for XenosError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidRoute { pattern, source } => {
                write!(f, "Invalid route pattern `{pattern}`: {source}")
            }
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for XenosError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidRoute { source, .. } => Some(source),
            Self::Io(err) => Some(err),
        }
    }
}

impl From<std::io::Error> for XenosError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

pub type Result<T> = std::result::Result<T, XenosError>;
