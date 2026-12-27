mod context;
mod loop_exec;
mod spawn;

pub(crate) use context::{try_with_core, with_core, CURRENT_CORE, CoreContext};
pub use spawn::{block_on, block_on_forever, run_workers, spawn_local, JoinHandle};


use crate::io::TcpStream;
use std::future::Future;
use std::io;
use std::os::fd::IntoRawFd;

pub fn run_worker<F, Fut>(std_listener: std::net::TcpListener, make_conn_fut: F) -> io::Result<()>
where
	F: Fn(TcpStream) -> Fut,
	Fut: Future<Output = ()> + 'static,
{
	block_on(async move {
		let fd = std_listener.into_raw_fd();
		let listener = crate::net::TcpListener::from_raw_fd(fd)?;
		loop {
			let stream = listener.accept().await?;
			spawn_local(make_conn_fut(stream));
		}
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::io::TcpStream;
	use crate::net::TcpListener;
	use crate::timer::sleep;
	use std::time::{Duration, Instant};

	#[test]
	fn rapid_connect_close_recycles_io_tokens() {
		block_on(async {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let addr = listener.local_addr().unwrap();

			spawn_local(async move {
				for _ in 0..500 {
					let mut s = listener.accept().await.unwrap();
					let _ = s.write_all(b"x").await;
				}
			});

			for _ in 0..500 {
				let mut c = TcpStream::connect(addr).await.unwrap();
				let mut b = [0u8; 1];
				assert_eq!(c.read(&mut b).await.unwrap(), 1);
				assert_eq!(b[0], b'x');
			}

			// Slab should have reclaimed all client tokens (only listener token remains)
			with_core(|c| {
				assert_eq!(c.io_wakers.borrow().next_key(), 1);
			});
		});
	}

	#[test]
	fn poller_wakes_on_timer_deadline() {
		block_on(async {
			let start = Instant::now();
			sleep(Duration::from_millis(30)).await;
			let elapsed = start.elapsed();
			assert!(
				elapsed >= Duration::from_millis(25),
				"woke too early: {elapsed:?}"
			);
		});
	}
}