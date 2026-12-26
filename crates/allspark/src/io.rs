use std::io::{self, Read, Write};
use std::net::SocketAddr;
use std::task::{Context, Poll};

use mio::net::TcpStream;
use mio::{Interest, Token};

use crate::reactor::with_core;

pub struct MioIo {
    stream: TcpStream,
    token: Token,
}

impl MioIo {
    pub fn from_mio(mut stream: TcpStream) -> io::Result<Self> {
        let token = with_core(|core| core.alloc_io_token());

        with_core(|core| {
	        core.registry
	            .register(&mut stream, token, Interest::READABLE | Interest::WRITABLE);

        });

        Ok(Self { stream, token })
    }

    pub async fn connect(addr: SocketAddr) -> io::Result<Self> {
        let stream = TcpStream::connect(addr)?;

        let mut io = Self::from_mio(stream)?;

        std::future::poll_fn(|cx| {
            if let Some(error) = io
                .stream
                .take_error()?
            {
                return Poll::Ready(Err(error));
            }

            match io
                .stream
                .peer_addr()
            {
                Ok(_) => Poll::Ready(Ok(())),
                Err(error)
                    if error.kind() == io::ErrorKind::NotConnected
                        || error.kind() == io::ErrorKind::WouldBlock =>
                {
                    io.park_waker(cx);

                    if io
                        .stream
                        .peer_addr()
                        .is_ok()
                    {
                        Poll::Ready(Ok(()))
                    }
                    else {
                        Poll::Pending
                    }
                }
                Err(error) => Poll::Ready(Err(error)),
            }
        })
        .await?;

        Ok(io)
    }

    pub fn park_waker(&mut self, cx: &Context<'_>) {
        with_core(|core| core.register_io_waker(self.token, cx.waker()));
    }

    pub fn try_read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream
            .read(buf)
    }

    pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        std::future::poll_fn(|cx| {
            match self
                .stream
                .read(buf)
            {
                Ok(n) => Poll::Ready(Ok(n)),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    self.park_waker(cx);
                    Poll::Pending
                }
                Err(error) => Poll::Ready(Err(error)),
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
                    Ok(0) => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
                    Ok(n) => buf = &buf[n..],
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        self.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(error) => return Poll::Ready(Err(error)),
                }
            }
            Poll::Ready(Ok(()))
        })
        .await
    }
}

impl Read for MioIo {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream
            .read(buf)
    }
}

impl Write for MioIo {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream
            .write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream
            .flush()
    }
}

/// Implementing `Drop` is required because `Mio` tokens are not automatically
/// cleaned up when they go out of scope
impl Drop for MioIo {
    fn drop(&mut self) {
        with_core(|core| {
            let _ = core
                .registry
                .deregister(&mut self.stream);
            core.free_io_token(self.token);
        });
    }
}
