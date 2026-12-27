use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::os::fd::RawFd;
use std::task::Poll;
use allspark::reactor::with_core;
use allspark::sys;

pub struct UdpSocket {
	fd: RawFd,
	token: usize,
}

impl UdpSocket {
	pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
		Self::bind_inner(addr, false)
	}

	pub fn bind_reuse_port<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
		Self::bind_inner(addr, true)
	}

	fn bind_inner<A: ToSocketAddrs>(addr: A, reuse_port: bool) -> io::Result<Self> {
		let addr = addr
			.to_socket_addrs()?
			.next()
			.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "could not resolve address"))?;

		let fd = sys::bind_socket(addr, libc::SOCK_DGRAM, reuse_port)?;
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
		let mut len = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
		if unsafe { libc::getsockname(self.fd, &mut storage as *mut _ as *mut _, &mut len) } < 0 {
			return Err(io::Error::last_os_error());
		}
		sys::sockaddr_to_std(&storage)
	}

	pub fn connect<A: ToSocketAddrs>(&self, addr: A) -> io::Result<()> {
		let addr = addr
			.to_socket_addrs()?
			.next()
			.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "could not resolve address"))?;
		let (sa, len) = sys::std_to_sockaddr(addr);
		if unsafe { libc::connect(self.fd, &sa as *const _ as *const _, len) } < 0 {
			Err(io::Error::last_os_error())
		} else {
			Ok(())
		}
	}

	#[inline]
	pub async fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
		std::future::poll_fn(|cx| {
			let n = unsafe { libc::recv(self.fd, buf.as_mut_ptr() as *mut _, buf.len(), 0) };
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
	pub async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
		std::future::poll_fn(|cx| {
			let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
			let mut len = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
			let n = unsafe {
				libc::recvfrom(
					self.fd,
					buf.as_mut_ptr() as *mut _,
					buf.len(),
					0,
					&mut storage as *mut _ as *mut _,
					&mut len,
				)
			};
			if n >= 0 {
				Poll::Ready(sys::sockaddr_to_std(&storage).map(|addr| (n as usize, addr)))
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
	pub async fn send(&self, buf: &[u8]) -> io::Result<usize> {
		std::future::poll_fn(|cx| {
			let n = unsafe { libc::send(self.fd, buf.as_ptr() as *const _, buf.len(), 0) };
			if n >= 0 {
				Poll::Ready(Ok(n as usize))
			} else {
				let err = io::Error::last_os_error();
				if err.kind() == io::ErrorKind::WouldBlock {
					with_core(|c| c.park_write(self.token, cx.waker()));
					Poll::Pending
				} else {
					Poll::Ready(Err(err))
				}
			}
		})
			.await
	}

	#[inline]
	pub async fn send_to(&self, buf: &[u8], target: SocketAddr) -> io::Result<usize> {
		let (sa, len) = sys::std_to_sockaddr(target);
		std::future::poll_fn(|cx| {
			let n = unsafe {
				libc::sendto(
					self.fd,
					buf.as_ptr() as *const _,
					buf.len(),
					0,
					&sa as *const _ as *const _,
					len,
				)
			};
			if n >= 0 {
				Poll::Ready(Ok(n as usize))
			} else {
				let err = io::Error::last_os_error();
				if err.kind() == io::ErrorKind::WouldBlock {
					with_core(|c| c.park_write(self.token, cx.waker()));
					Poll::Pending
				} else {
					Poll::Ready(Err(err))
				}
			}
		})
			.await
	}
}

impl Drop for UdpSocket {
	fn drop(&mut self) {
		crate::reactor::try_with_core(|c| c.free_io(self.token));
		unsafe { libc::close(self.fd); }
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::net::SocketAddr;
	use allspark::{block_on, spawn_local};

	#[test]
	fn udp_recv_works() {
		block_on(async {
			let recv_addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
			let receiver = UdpSocket::bind(recv_addr).unwrap();

			let mut sa: libc::sockaddr_in = unsafe { std::mem::zeroed() };
			let mut len = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
			unsafe {
				libc::getsockname(receiver.fd, &mut sa as *mut _ as *mut _, &mut len);
			}
			let bound_port = u16::from_be(sa.sin_port);
			let target: SocketAddr = format!("127.0.0.1:{bound_port}").parse().unwrap();

			spawn_local(async move {
				let std_udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
				std_udp.send_to(b"hello-udp", target).unwrap();
			});

			let mut buf = [0u8; 64];
			let n = receiver.recv(&mut buf).await.unwrap();
			assert_eq!(&buf[..n], b"hello-udp");
		});
	}
}