use crate::MioIo;
use hyper::rt::{Read, ReadBufCursor, Write};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use std::io::{self, Read as _, Write as _};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

#[derive(Clone)]
pub struct TlsClientConfig(Arc<ClientConfig>);

impl Default for TlsClientConfig {
    fn default() -> Self {
        let roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
	    let mut config = rustls::ClientConfig::builder()
		    .with_root_certificates(roots)
		    .with_no_client_auth();
	    config.alpn_protocols = vec![b"http/1.1".to_vec()];
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Self(Arc::new(config))
    }
}

pub struct TlsStream {
    io: MioIo,
    conn: ClientConnection,
}

impl TlsStream {
    pub async fn connect(io: MioIo, config: &TlsClientConfig, server_name: String) -> io::Result<Self> {
        let server_name =
            ServerName::try_from(server_name).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let conn = ClientConnection::new(Arc::clone(&config.0), server_name)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let mut stream = Self { io, conn };
        std::future::poll_fn(|cx| stream.poll_handshake(cx)).await?;
        Ok(stream)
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
	                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
		                self.io.park_waker(cx);
		                break;
	                }
                    Err(error) => return Poll::Ready(Err(error)),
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
                    Ok(0) => {
                        return Poll::Ready(Err(io::Error::from(io::ErrorKind::UnexpectedEof)));
                    }
                    Ok(_) => {
                        if let Err(error) = self
                            .conn
                            .process_new_packets()
                        {
                            return Poll::Ready(Err(io::Error::new(io::ErrorKind::InvalidData, error)));
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        self.io
                            .park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(error) => return Poll::Ready(Err(error)),
                }
            }
        }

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
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    self.io
                        .park_waker(cx);
                    return Poll::Pending;
                }
                Err(error) => return Poll::Ready(Err(error)),
            }
        }

        Poll::Ready(Ok(()))
    }
}

impl Read for TlsStream {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, mut buf: ReadBufCursor<'_>) -> Poll<io::Result<()>> {
		let this = self.as_mut().get_mut();

	    while this.conn.wants_write() {
		    match this.conn.write_tls(&mut this.io) {
			    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
			    Ok(_) => {}
			    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
				    this.io.park_waker(cx);
				    break;
			    }
			    Err(e) => return Poll::Ready(Err(e)),
		    }
	    }

        loop {
            let read = unsafe {
                let uninit = buf.as_mut();
                let slice = std::slice::from_raw_parts_mut(uninit.as_mut_ptr() as *mut u8, uninit.len());
                self.conn
                    .reader()
                    .read(slice)
            };
            match read {
                Ok(n) => {
                    if n > 0 {
                        unsafe { buf.advance(n) };
                    }
                    return Poll::Ready(Ok(()));
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => return Poll::Ready(Err(error)),
            }

            let this = self
                .as_mut()
                .get_mut();
            match this
                .conn
                .read_tls(&mut this.io)
            {
                Ok(0) => return Poll::Ready(Ok(())),
                Ok(_) => {
                    if let Err(error) = this
                        .conn
                        .process_new_packets()
                    {
                        return Poll::Ready(Err(io::Error::new(io::ErrorKind::InvalidData, error)));
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    this.io
                        .park_waker(cx);
                    return Poll::Pending;
                }
                Err(error) => return Poll::Ready(Err(error)),
            }
        }
    }
}

impl Write for TlsStream {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let n = match self
            .conn
            .writer()
            .write(buf)
        {
            Ok(n) => n,
            Err(error) => return Poll::Ready(Err(error)),
        };
        while self
            .conn
            .wants_write()
        {
            let this = self
                .as_mut()
                .get_mut();
            match this
                .conn
                .write_tls(&mut this.io)
            {
                Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    this.io
                        .park_waker(cx);
                    break;
                }
                Err(error) => return Poll::Ready(Err(error)),
            }
        }

        Poll::Ready(Ok(n))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self
            .conn
            .wants_write()
        {
            let this = self
                .as_mut()
                .get_mut();
            match this
                .conn
                .write_tls(&mut this.io)
            {
                Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    this.io
                        .park_waker(cx);
                    return Poll::Pending;
                }
                Err(error) => return Poll::Ready(Err(error)),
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

#[cfg(test)]
mod tests {
    #[test]
    fn default_client_config_builds() {
        let _config = super::TlsClientConfig::default();
    }
}
