use crate::reactor::with_core;
use mio::net::TcpStream;
use mio::{Interest, Token};
use std::io::{self, Read as _, Write as _};
use std::net::SocketAddr;
use std::task::{Context, Poll};

pub struct MioIo {
    stream: TcpStream,
    token: Token,
    interest: Interest,
}
impl io::Read for MioIo {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream
            .read(buf)
    }
}
impl io::Write for MioIo {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream
            .write(buf)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        self.stream
            .flush()
    }
}

impl MioIo {
    pub fn from_mio(mut stream: TcpStream) -> io::Result<Self> {
        let token = with_core(|c| c.alloc_io_token());
        with_core(|c| {
            c.registry
                .register(&mut stream, token, Interest::READABLE | Interest::WRITABLE)
        })?;
        Ok(Self {
            stream,
            token,
            interest: Interest::READABLE | Interest::WRITABLE,
        })
    }

    #[inline]
    pub fn park_waker(&mut self, cx: &Context<'_>) {
        with_core(|c| c.register_io_waker(self.token, cx.waker()));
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
						io.park_waker(cx);
						// Re-check once after registering waker to avoid edge-triggered race
						if io.stream.peer_addr().is_ok() {
							Poll::Ready(Ok(()))
						} else {
							Poll::Pending
						}
					}
				Err(e) => Poll::Ready(Err(e)),
			}
		})
			.await?;

		Ok(io)
	}

    pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        std::future::poll_fn(|cx| {
            match self
                .stream
                .read(buf)
            {
                Ok(n) => Poll::Ready(Ok(n)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.park_waker(cx);
                    Poll::Pending
                }
                Err(e) => Poll::Ready(Err(e)),
            }
        })
        .await
    }

    pub async fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        std::future::poll_fn(|cx| {
            while !buf.is_empty() {
                match self
                    .stream
                    .write(buf)
                {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(n) => buf = &buf[n..],
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        self.park_waker(cx);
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
            let _ = c
                .registry
                .deregister(&mut self.stream);
            c.free_io_token(self.token);
        });
    }
}
