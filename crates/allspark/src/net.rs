use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::task::Poll;

use mio::net::{TcpListener as MioTcpListener, UdpSocket as MioUdpSocket};
use mio::{Interest, Token};

use crate::io::MioIo;
use crate::reactor::with_core;

pub struct TcpListener {
    inner: MioTcpListener,
    token: Token,
}

impl TcpListener {
    pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<Self> {
        let addr = addr
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "could not resolve address")
            })?;

        let mut inner = MioTcpListener::bind(addr)?;

        let token = with_core(|c| c.alloc_io_token());

        with_core(|c| {
            c.registry
                .register(&mut inner, token, Interest::READABLE)
        })?;

        Ok(Self { inner, token })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.inner
            .local_addr()
    }

    pub async fn accept(&self) -> io::Result<(MioIo, SocketAddr)> {
        std::future::poll_fn(|cx| {
            match self
                .inner
                .accept()
            {
                Ok((stream, addr)) => {
                    let _ = stream.set_nodelay(true);

                    Poll::Ready(MioIo::from_mio(stream).map(|io| (io, addr)))
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    with_core(|c| c.register_io_waker(self.token, cx.waker()));

                    Poll::Pending
                }
                Err(e) => Poll::Ready(Err(e)),
            }
        })
        .await
    }
}

impl Drop for TcpListener {
    fn drop(&mut self) {
        with_core(|c| {
            let _ = c
                .registry
                .deregister(&mut self.inner);

            c.free_io_token(self.token);
        });
    }
}

pub struct UdpSocket {
    inner: MioUdpSocket,
    token: Token,
}

impl UdpSocket {
    pub fn bind(addr: SocketAddr) -> io::Result<Self> {
        let mut inner = MioUdpSocket::bind(addr)?;

        let token = with_core(|c| c.alloc_io_token());

        with_core(|c| {
            c.registry
                .register(&mut inner, token, Interest::READABLE | Interest::WRITABLE)
        })?;

        Ok(Self { inner, token })
    }

    pub async fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        std::future::poll_fn(|cx| {
            match self
                .inner
                .recv_from(buf)
            {
                Ok(res) => Poll::Ready(Ok(res)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    with_core(|c| c.register_io_waker(self.token, cx.waker()));

                    Poll::Pending
                }
                Err(e) => Poll::Ready(Err(e)),
            }
        })
        .await
    }

    pub async fn send_to(&self, buf: &[u8], target: SocketAddr) -> io::Result<usize> {
        std::future::poll_fn(|cx| {
            match self
                .inner
                .send_to(buf, target)
            {
                Ok(n) => Poll::Ready(Ok(n)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    with_core(|c| c.register_io_waker(self.token, cx.waker()));

                    Poll::Pending
                }
                Err(e) => Poll::Ready(Err(e)),
            }
        })
        .await
    }
}

impl Drop for UdpSocket {
    fn drop(&mut self) {
        with_core(|c| {
            let _ = c
                .registry
                .deregister(&mut self.inner);

            c.free_io_token(self.token);
        });
    }
}
