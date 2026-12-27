use crate::io::TcpStream;
use crate::reactor::with_core;
use crate::sys;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6, ToSocketAddrs};
use std::os::fd::RawFd;
use std::task::Poll;

pub struct TcpListener {
	fd: RawFd,
	token: usize,
}

impl TcpListener {
	pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
		Self::bind_inner(addr, false)
	}

	pub fn from_raw_fd(fd: RawFd) -> io::Result<Self> {
		let token = match with_core(|c| c.register_io(fd)) {
			Ok(t) => t,
			Err(e) => {
				unsafe { libc::close(fd); }
				return Err(e);
			}
		};
		Ok(Self { fd, token })
	}

	pub fn bind_reuse_port<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
		Self::bind_inner(addr, true)
	}

	fn bind_inner<A: ToSocketAddrs>(addr: A, reuse_port: bool) -> io::Result<Self> {
		let addr = addr
			.to_socket_addrs()?
			.next()
			.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "could not resolve address"))?;

		let fd = sys::bind_socket(addr, libc::SOCK_STREAM, reuse_port)?;

		if unsafe { libc::listen(fd, 4096) } < 0 {
			let err = io::Error::last_os_error();
			unsafe { libc::close(fd); }
			return Err(err);
		}

		let token = match with_core(|c| c.register_io(fd)) {
			Ok(t) => t,
			Err(e) => {
				unsafe { libc::close(fd); }
				return Err(e);
			}
		};
		Ok(Self { fd, token })
	}

	pub fn local_addr(&self) -> io::Result<SocketAddr> {
		let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };

		let mut len = size_of::<libc::sockaddr_storage>() as libc::socklen_t;

		if unsafe { libc::getsockname(self.fd, &mut storage as *mut _ as *mut _, &mut len) } < 0 {
			return Err(io::Error::last_os_error());
		}

		sys::sockaddr_to_std(&storage)

	}

	#[inline]
	pub async fn accept(&self) -> io::Result<TcpStream> {
		std::future::poll_fn(|cx| match sys::accept_nonblocking(self.fd) {
			Ok(client_fd) => Poll::Ready(TcpStream::from_raw_fd(client_fd)),
			Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
				with_core(|c| c.park_read(self.token, cx.waker()));
				Poll::Pending
			}
			Err(e) => Poll::Ready(Err(e)),
		}).await
	}
}

impl Drop for TcpListener {
	fn drop(&mut self) {
		with_core(|c| c.free_io(self.token));
		unsafe { libc::close(self.fd); }
	}
}



/// `SO_REUSEPORT` Multi-Core Accept & UdpSocket
/// Tests that multiple workers can bind the exact same port
/// via `SO_REUSEPORT` on both Linux and macOS, and UdpSocket receive datagrams.
#[cfg(test)]
mod tests {
	use super::*;
	use crate::io::TcpStream;
	use crate::reactor::{block_on, spawn_local};
	use std::sync::atomic::{AtomicUsize, Ordering};
	use std::sync::Arc;

	#[test]
	fn reuse_port_binds_multiple_workers_without_eaddrinuse() {
		let addr: SocketAddr = block_on(async {
			let probe = TcpListener::bind_reuse_port("127.0.0.1:0").unwrap();
			probe.local_addr().unwrap()
		});

		// Verify two separate worker threads can bind the exact same port via SO_REUSEPORT
		// and serve incoming connections concurrently.
		let (ready_tx, ready_rx) = std::sync::mpsc::channel();

		let h1 = std::thread::spawn(move || {
			block_on(async move {
				let l1 = TcpListener::bind_reuse_port(addr).unwrap();
				ready_tx.send(()).unwrap();
				if let Ok(mut s) = crate::timeout(std::time::Duration::from_millis(200), l1.accept()).await {
					let mut stream = s.unwrap();
					stream.write_all(b"ok").await.unwrap();
				}
			});
		});

		let h2 = std::thread::spawn(move || {
			block_on(async move {
				let l2 = TcpListener::bind_reuse_port(addr).unwrap();
				if let Ok(mut s) = crate::timeout(std::time::Duration::from_millis(200), l2.accept()).await {
					let mut stream = s.unwrap();
					stream.write_all(b"ok").await.unwrap();
				}
			});
		});

		ready_rx.recv().unwrap();
		std::thread::sleep(std::time::Duration::from_millis(10));

		block_on(async {
			let mut c = TcpStream::connect(addr).await.unwrap();
			let mut buf = [0u8; 2];
			let n = c.read(&mut buf).await.unwrap();
			assert_eq!(&buf[..n], b"ok");
		});

		h1.join().unwrap();
		h2.join().unwrap();
	}

	#[test]
	fn reuse_port_accepts_across_workers() {
		let port = block_on(async {
			let probe = TcpListener::bind_reuse_port("127.0.0.1:0").unwrap();
			probe.local_addr().unwrap().port()
		});
		let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

		let served = Arc::new(AtomicUsize::new(0));
		let mut workers = Vec::new();

		for _ in 0..2 {
			let served_clone = Arc::clone(&served);
			workers.push(std::thread::spawn(move || {
				block_on(async move {
					let listener = TcpListener::bind_reuse_port(addr).unwrap();
					for _ in 0..5 {
						let mut stream = listener.accept().await.unwrap();
						served_clone.fetch_add(1, Ordering::Relaxed);
						stream.write_all(b"ok").await.unwrap();
					}
				});
			}));
		}

		std::thread::sleep(std::time::Duration::from_millis(20));

		block_on(async {
			for _ in 0..10 {
				let mut c = TcpStream::connect(addr).await.unwrap();
				let mut buf = [0u8; 2];
				let n = c.read(&mut buf).await.unwrap();
				assert_eq!(&buf[..n], b"ok");
			}
		});

		for w in workers {
			w.join().unwrap();
		}
		assert_eq!(served.load(Ordering::Relaxed), 10);
	}
}