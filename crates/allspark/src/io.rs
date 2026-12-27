use crate::reactor::{try_with_core, with_core};
use crate::{block_on, spawn_local, sys, TcpListener};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr};
use std::os::fd::RawFd;
use std::rc::Rc;
use std::task::{Context, Poll};

pub struct TcpStream {
	fd: RawFd,
	token: usize,
}

pub struct ReadHalf(Rc<TcpStream>);
pub struct WriteHalf(Rc<TcpStream>);

impl ReadHalf {
	#[inline]
	pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		self.0.read_inner(buf).await
	}
}

impl WriteHalf {
	#[inline]
	pub async fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
		self.0.write_all_inner(buf).await
	}

	#[inline]
	pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
		self.0.shutdown(how)
	}
}

impl TcpStream {
	#[inline]
	pub fn from_raw_fd(fd: RawFd) -> io::Result<Self> {
		sys::set_tcp_nodelay(fd);
		let token = with_core(|c| c.register_io(fd))?;
		Ok(Self { fd, token })
	}

	#[inline]
	pub fn split(self) -> (ReadHalf, WriteHalf) {
		let shared = Rc::new(self);
		(ReadHalf(Rc::clone(&shared)), WriteHalf(shared))
	}

	pub fn peer_addr(&self) -> io::Result<SocketAddr> {
		let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
		let mut len = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
		if unsafe { libc::getpeername(self.fd, &mut storage as *mut _ as *mut _, &mut len) } < 0 {
			return Err(io::Error::last_os_error());
		}
		sys::sockaddr_to_std(&storage)
	}

	pub fn local_addr(&self) -> io::Result<SocketAddr> {
		let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
		let mut len = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
		if unsafe { libc::getsockname(self.fd, &mut storage as *mut _ as *mut _, &mut len) } < 0 {
			return Err(io::Error::last_os_error());
		}
		sys::sockaddr_to_std(&storage)
	}

	pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
		let flag = match how {
			Shutdown::Read => libc::SHUT_RD,
			Shutdown::Write => libc::SHUT_WR,
			Shutdown::Both => libc::SHUT_RDWR,
		};
		if unsafe { libc::shutdown(self.fd, flag) } < 0 {
			Err(io::Error::last_os_error())
		} else {
			Ok(())
		}
	}

	#[inline]
	pub fn park_waker(&mut self, cx: &Context<'_>) {
		with_core(|c| {
			c.park_read(self.token, cx.waker());
			c.park_write(self.token, cx.waker());
		});
	}

	pub async fn connect(addr: SocketAddr) -> io::Result<Self> {
		let bind_any: SocketAddr = if addr.is_ipv4() {
			"0.0.0.0:0".parse().unwrap()
		} else {
			"[::]:0".parse().unwrap()
		};
		let fd = sys::bind_socket(bind_any, libc::SOCK_STREAM, false)?;
		let stream = match Self::from_raw_fd(fd) {
			Ok(s) => s,
			Err(e) => {
				unsafe { libc::close(fd); }
				return Err(e);
			}
		};

		let res = match addr {
			SocketAddr::V4(v4) => {
				let mut sa: libc::sockaddr_in = unsafe { std::mem::zeroed() };
				#[cfg(target_os = "macos")]
				{ sa.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8; }
				sa.sin_family = libc::AF_INET as libc::sa_family_t;
				sa.sin_port = v4.port().to_be();
				sa.sin_addr.s_addr = u32::from_ne_bytes(v4.ip().octets());
				unsafe { libc::connect(fd, &sa as *const _ as *const _, std::mem::size_of::<libc::sockaddr_in>() as u32) }
			}
			SocketAddr::V6(v6) => {
				let mut sa: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
				#[cfg(target_os = "macos")]
				{ sa.sin6_len = std::mem::size_of::<libc::sockaddr_in6>() as u8; }
				sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
				sa.sin6_port = v6.port().to_be();
				sa.sin6_flowinfo = v6.flowinfo();
				sa.sin6_addr.s6_addr = v6.ip().octets();
				sa.sin6_scope_id = v6.scope_id();
				unsafe { libc::connect(fd, &sa as *const _ as *const _, std::mem::size_of::<libc::sockaddr_in6>() as u32) }
			}
		};

		if res < 0 {
			let err = io::Error::last_os_error();
			if err.raw_os_error() != Some(libc::EINPROGRESS) {
				return Err(err);
			}
		}

		std::future::poll_fn(|cx| {
			let mut so_err: libc::c_int = 0;
			let mut len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
			let r = unsafe {
				libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_ERROR, &mut so_err as *mut _ as *mut _, &mut len)
			};
			if r < 0 {
				return Poll::Ready(Err(io::Error::last_os_error()));
			}
			if so_err != 0 {
				return Poll::Ready(Err(io::Error::from_raw_os_error(so_err)));
			}
			if stream.peer_addr().is_ok() {
				Poll::Ready(Ok(()))
			} else {
				with_core(|c| c.park_write(stream.token, cx.waker()));
				Poll::Pending
			}
		})
			.await?;

		Ok(stream)
	}

	#[inline]
	pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		self.read_inner(buf).await
	}

	#[inline]
	pub async fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
		self.write_all_inner(buf).await
	}

	#[inline]
	async fn read_inner(&self, buf: &mut [u8]) -> io::Result<usize> {
		std::future::poll_fn(|cx| {
			let n = unsafe { libc::read(self.fd, buf.as_mut_ptr() as *mut _, buf.len()) };
			if n >= 0 {
				Poll::Ready(Ok(n as usize))
			} else {
				let err = io::Error::last_os_error();
				if err.kind() == io::ErrorKind::WouldBlock {
					with_core(|c| c.park_read(self.token, cx.waker()));
					Poll::Pending
				} else {
					Poll::Ready(Err(err))
				}
			}
		})
			.await
	}

	#[inline]
	async fn write_all_inner(&self, mut buf: &[u8]) -> io::Result<()> {
		std::future::poll_fn(|cx| {
			while !buf.is_empty() {
				let n = unsafe { libc::write(self.fd, buf.as_ptr() as *const _, buf.len()) };
				if n > 0 {
					buf = &buf[n as usize..];
				} else if n == 0 {
					return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero)));
				} else {
					let err = io::Error::last_os_error();
					if err.kind() == io::ErrorKind::WouldBlock {
						with_core(|c| c.park_write(self.token, cx.waker()));
						return Poll::Pending;
					}
					return Poll::Ready(Err(err));
				}
			}
			Poll::Ready(Ok(()))
		})
			.await
	}
}

impl Read for TcpStream {
	#[inline]
	fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		let n = unsafe { libc::read(self.fd, buf.as_mut_ptr() as *mut _, buf.len()) };
		if n >= 0 { Ok(n as usize) } else { Err(io::Error::last_os_error()) }
	}
}

impl Write for TcpStream {
	#[inline]
	fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
		let n = unsafe { libc::write(self.fd, buf.as_ptr() as *const _, buf.len()) };
		if n >= 0 { Ok(n as usize) } else { Err(io::Error::last_os_error()) }
	}

	#[inline]
	fn flush(&mut self) -> io::Result<()> {
		Ok(())
	}
}

impl Drop for TcpStream {
	#[inline]
	fn drop(&mut self) {
		try_with_core(|c| c.free_io(self.token));
		unsafe { libc::close(self.fd); }
	}
}

#[test]
fn split_stream_concurrent_read_write_and_shutdown() {
	block_on(async {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();

		spawn_local(async move {
			let mut s = listener.accept().await.unwrap();
			let mut buf = [0u8; 64];
			loop {
				let n = s.read(&mut buf).await.unwrap();
				if n == 0 {
					break;
				}
				s.write_all(&buf[..n]).await.unwrap();
			}
		});

		let client = TcpStream::connect(addr).await.unwrap();
		assert_eq!(client.peer_addr().unwrap(), addr);
		let (mut rd, mut wr) = client.split();

		let writer = spawn_local(async move {
			for _ in 0..100 {
				wr.write_all(b"duplex-msg").await.unwrap();
			}
			wr.shutdown(Shutdown::Write).unwrap();
		});

		let reader = spawn_local(async move {
			let mut total = 0;
			let mut buf = [0u8; 128];
			loop {
				let n = rd.read(&mut buf).await.unwrap();
				if n == 0 {
					break;
				}
				total += n;
			}
			total
		});

		writer.await;
		assert_eq!(reader.await, 1000);
	});
}
