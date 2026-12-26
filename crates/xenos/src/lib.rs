#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate self as xenos;

mod middleware;
mod router;
mod server;
mod static_files;
mod errors;
mod conn;

pub use allspark::{main, test};
pub use conn::*;
pub use inventory;
pub use middleware::{MiddlewareFn, XNext};
pub use router::*;
pub use server::XenosServer;
pub use errors::{XenosError};
pub use xenos_macros::{ApiError, Error, delete, generate_http_methods, get, patch, post, put};

#[cfg(feature = "open-api")]
mod open_api;



#[cfg(feature = "tls")]
pub use allspark::tls;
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

    #[inline]
    fn record() {
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    }

    pub struct CountingAllocator;

    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            record();
            // SAFETY: Unsafe required to interact with C SYSCALLS
            unsafe { System.alloc(layout) }
        }
	    // SAFETY: Unsafe required to interact with C SYSCALLS
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            record();
            // SAFETY: Unsafe required to interact with C SYSCALLS
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            record();
            // SAFETY: Unsafe required to interact with C SYSCALLS
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static GLOBAL: CountingAllocator = CountingAllocator;
}

pub type Result<T> = std::result::Result<T, XenosError>;
