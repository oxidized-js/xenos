use crate::reactor::with_core;
use hyper::rt::{Read, ReadBufCursor, Write};
use mio::net::TcpStream;
use mio::{Interest, Token};
use std::io::{self, Read as _, Write as _};
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};

pub struct MioIo {
	stream: TcpStream,
	token: Token,
	interest: Interest,
}

impl MioIo {
	pub fn from_mio(mut stream: TcpStream) -> io::Result<Self> {
		let token = with_core(|c| c.alloc_io_token());
		let interest = Interest::READABLE | Interest::WRITABLE;
		with_core(|c| c.registry.register(&mut stream, token, interest))?;
		Ok(Self {
			stream,
			token,
			interest,
		})
	}

	pub async fn connect(addr: SocketAddr) -> io::Result<Self> {
		let stream = TcpStream::connect(addr)?;
		let mut io = Self::from_mio(stream)?;

		std::future::poll_fn(|cx| {
			if let Some(err) = io.stream.take_error()? {
				return Poll::Ready(Err(err));
			}
			match io.stream.peer_addr() {
				Ok(_) => Poll::Ready(Ok(())),
				Err(e)
				if e.kind() == io::ErrorKind::NotConnected
					|| e.kind() == io::ErrorKind::WouldBlock =>
					{
						io.park(Interest::WRITABLE, cx);
						Poll::Pending
					}
				Err(e) => Poll::Ready(Err(e)),
			}
		})
			.await?;

		Ok(io)
	}

	fn park(&mut self, needed: Interest, cx: &Context<'_>) {
		if !self.interest.eq(&needed) {
			self.interest |= needed;
			with_core(|c| {
				let _ = c.registry.reregister(&mut self.stream, self.token, self.interest);
			});
		}
		with_core(|c| c.register_io_waker(self.token, cx.waker()));
	}

	pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
		std::future::poll_fn(|cx| match self.stream.read(buf) {
			Ok(n) => Poll::Ready(Ok(n)),
			Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
				self.park(Interest::READABLE, cx);
				Poll::Pending
			}
			Err(e) => Poll::Ready(Err(e)),
		})
			.await
	}

	pub async fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
		std::future::poll_fn(|cx| {
			while !buf.is_empty() {
				match self.stream.write(buf) {
					Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
					Ok(n) => buf = &buf[n..],
					Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
						self.park(Interest::WRITABLE, cx);
						return Poll::Pending;
					}
					Err(e) => return Poll::Ready(Err(e)),
				}
			}
			Poll::Ready(Ok(()))
		})
			.await
	}
}

impl Drop for MioIo {
	fn drop(&mut self) {
		with_core(|c| {
			let _ = c.registry.deregister(&mut self.stream);
			c.free_io_token(self.token);
		});
	}
}

impl Read for MioIo {
	fn poll_read(
		mut self: Pin<&mut Self>,
		cx: &mut Context<'_>,
		mut buf: ReadBufCursor<'_>,
	) -> Poll<io::Result<()>> {
		let n = unsafe {
			let uninit = buf.as_mut();
			let slice = std::slice::from_raw_parts_mut(uninit.as_mut_ptr() as *mut u8, uninit.len());
			match self.stream.read(slice) {
				Ok(n) => n,
				Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
					self.park(Interest::READABLE, cx);
					return Poll::Pending;
				}
				Err(e) => return Poll::Ready(Err(e)),
			}
		};
		unsafe { buf.advance(n) };
		Poll::Ready(Ok(()))
	}
}

impl Write for MioIo {
	fn poll_write(
		mut self: Pin<&mut Self>,
		cx: &mut Context<'_>,
		buf: &[u8],
	) -> Poll<io::Result<usize>> {
		match self.stream.write(buf) {
			Ok(n) => Poll::Ready(Ok(n)),
			Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
				self.park(Interest::WRITABLE, cx);
				Poll::Pending
			}
			Err(e) => Poll::Ready(Err(e)),
		}
	}

	fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
		match self.stream.flush() {
			Ok(()) => Poll::Ready(Ok(())),
			Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
				self.park(Interest::WRITABLE, cx);
				Poll::Pending
			}
			Err(e) => Poll::Ready(Err(e)),
		}
	}

	fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
		match self.stream.shutdown(std::net::Shutdown::Write) {
			Ok(()) => Poll::Ready(Ok(())),
			Err(e) if e.kind() == io::ErrorKind::NotConnected => Poll::Ready(Ok(())),
			Err(e) => Poll::Ready(Err(e)),
		}
	}
}
