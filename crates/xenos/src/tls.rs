use allspark::MioIo;
use hyper::rt::{Read, ReadBufCursor, Write};
use rustls::{ServerConfig, ServerConnection};
use std::future::poll_fn;
use std::io::{self, Read as _, Write as _};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

pub struct RtlsStream {
    io: MioIo,
    conn: ServerConnection,
}

impl RtlsStream {
    /// Performs an async TLS handshake over `MioIo` using raw `rustls::ServerConnection`.
    pub async fn accept(io: MioIo, config: Arc<ServerConfig>) -> io::Result<Self> {
        let conn = ServerConnection::new(config).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let mut stream = Self { io, conn };

        poll_fn(|cx| stream.poll_handshake(cx)).await?;
        Ok(stream)
    }

    pub fn is_h2(&self) -> bool {
        self.conn
            .alpn_protocol()
            == Some(b"h2")
    }

    fn poll_handshake(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self
            .conn
            .is_handshaking()
        {
            while self
                .conn
                .wants_write()
            {
                match self
                    .conn
                    .write_tls(&mut self.io)
                {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        self.io
                            .park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }

            if self
                .conn
                .wants_read()
            {
                match self
                    .conn
                    .read_tls(&mut self.io)
                {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::UnexpectedEof))),
                    Ok(_) => {
                        self.conn
                            .process_new_packets()
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        self.io
                            .park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }
        }

        // Flush any final handshake Finished flight
        while self
            .conn
            .wants_write()
        {
            match self
                .conn
                .write_tls(&mut self.io)
            {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.io
                        .park_waker(cx);
                    return Poll::Pending;
                }
                Err(e) => return Poll::Ready(Err(e)),
            }
        }

        Poll::Ready(Ok(()))
    }
}

impl Read for RtlsStream {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, mut buf: ReadBufCursor<'_>) -> Poll<io::Result<()>> {
        loop {
            // 1. Drain any already-decrypted plaintext bytes first
            let read_res = unsafe {
                let uninit = buf.as_mut();
                let slice = std::slice::from_raw_parts_mut(uninit.as_mut_ptr() as *mut u8, uninit.len());
                self.conn
                    .reader()
                    .read(slice)
            };

            match read_res {
                Ok(n) if n > 0 => {
                    unsafe { buf.advance(n) };
                    return Poll::Ready(Ok(()));
                }
                Ok(_) => return Poll::Ready(Ok(())), // Clean TLS EOF
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Poll::Ready(Err(e)),
            }

            // 2. Pull more encrypted TLS records from `MioIo`
            match self
                .conn
                .read_tls(&mut self.io)
            {
                Ok(0) => return Poll::Ready(Ok(())),
                Ok(_) => {
                    self.conn
                        .process_new_packets()
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.io
                        .park_waker(cx);
                    return Poll::Pending;
                }
                Err(e) => return Poll::Ready(Err(e)),
            }
        }
    }
}

impl Write for RtlsStream {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let n = self
            .conn
            .writer()
            .write(buf)?;
        while self
            .conn
            .wants_write()
        {
            match self
                .conn
                .write_tls(&mut self.io)
            {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.io
                        .park_waker(cx);
                    // Plaintext was already buffered into `conn.writer()`, so report `Ok(n)`
                    break;
                }
                Err(e) => return Poll::Ready(Err(e)),
            }
        }
        Poll::Ready(Ok(n))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self
            .conn
            .wants_write()
        {
            match self
                .conn
                .write_tls(&mut self.io)
            {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    self.io
                        .park_waker(cx);
                    return Poll::Pending;
                }
                Err(e) => return Poll::Ready(Err(e)),
            }
        }
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.conn
            .send_close_notify();
        self.poll_flush(cx)
    }
}
