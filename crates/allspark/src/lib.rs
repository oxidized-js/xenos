#![cfg_attr(docsrs, feature(doc_cfg))]

//! A lightweight, thread-per-core async runtime built on [`libc's`](https://crates.io/crates/libc) epoll bindings.
//!
//! ## Features:
//! - Cross thread task wakers
//! - Timers
//! - TCP/UDP networking
//! - TLS
//!
//! ## Examples
//! ### Timers and Async
//! ```rust
#![doc = include_str!("../examples/timeout.rs")]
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
mod sys;
pub mod signal;

#[cfg(feature = "tls")]
pub mod tls;


#[cfg(feature = "tls")]
pub use tls::{RtlsStream, TlsStream, default_client_config};

pub use allspark_macros::{main, test};
pub use blocking::spawn_blocking;
pub use sys::*;
pub use io::{TcpStream, WriteHalf, ReadHalf};
pub use net::{TcpListener, UdpSocket, UnixListener, UnixStream};
pub use signal::*;
pub use reactor::{block_on, block_on_forever, run_worker, run_workers, spawn_local, JoinHandle};
pub use sync::{Receiver, RecvError, Sender, oneshot, channel, local_channel, MpscReceiver, MpscSender};
pub use timer::{Elapsed, Sleep, sleep, timeout};



