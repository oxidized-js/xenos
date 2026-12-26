#![cfg_attr(docsrs, feature(doc_cfg))]

//! A lightweight, thread-per-core async runtime built on [`mio`](https://crates.io/crates/mio) with low-overhead, cross-thread task wakers, timers, TCP/UDP networking, and TLS.
//! ## Examples
//! ### Timers and Async
//! ```rust
//! 
//! #![doc = include_str!("../examples/timeout.rs")]
//! ```

extern crate self as allspark;

mod blocking;
mod io;
mod net;
mod reactor;
mod slab;
mod sync;
mod timer;
mod waker;

#[cfg(feature = "tls")]
pub mod tls;

pub use allspark_macros::{main, test};
pub use blocking::spawn_blocking;
pub use io::MioIo;
pub use net::{TcpListener, UdpSocket};
pub use reactor::{block_on, run_worker, spawn_local};
pub use sync::{Receiver, RecvError, Sender, oneshot};
pub use timer::{Elapsed, Sleep, sleep, timeout};
#[cfg(feature = "tls")]
pub use tls::{RtlsStream, TlsStream, default_client_config};
