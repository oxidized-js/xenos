
use rustls::pki_types::ServerName;
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection,
};
use crate::io::TcpStream;
use std::future::poll_fn;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::task::{Context, Poll};

pub fn default_client_config() -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let mut config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("ring supports rustls default protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(config)
}

#[derive(Clone)]
pub struct TlsClientConfig(Arc<ClientConfig>);

impl Default for TlsClientConfig {
    fn default() -> Self {
        Self(default_client_config())
    }
}

pub struct TlsStream {
    io: TcpStream,
    conn: ClientConnection,
}

impl TlsStream {
    pub async fn connect(io: TcpStream, config: &TlsClientConfig, server_name: String) -> io::Result<Self> {
        let server_name =
            ServerName::try_from(server_name).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let conn = ClientConnection::new(Arc::clone(&config.0), server_name)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut stream = Self { io, conn };
        poll_fn(|cx| stream.poll_handshake(cx)).await?;
        Ok(stream)
    }

    pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        poll_fn(|cx| {
            let this = &mut *self;
            loop {
                match this.conn.reader().read(buf) {
                    Ok(n) => return Poll::Ready(Ok(n)),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Poll::Ready(Err(e)),
                }

                while this.conn.wants_write() {
                    match this.conn.write_tls(&mut this.io) {
                        Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            this.io.park_waker(cx);
                            return Poll::Pending;
                        }
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                }

                match this.conn.read_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Ok(0)),
                    Ok(_) => {
                        if let Err(e) = this.conn.process_new_packets() {
                            return Poll::Ready(Err(io::Error::new(io::ErrorKind::InvalidData, e)));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }
        })
        .await
    }

    pub async fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        poll_fn(|cx| {
            let this = &mut *self;
            while !buf.is_empty() {
                match this.conn.writer().write(buf) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(n) => buf = &buf[n..],
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock && this.conn.wants_write() => {}
                    Err(e) => return Poll::Ready(Err(e)),
                }

                while this.conn.wants_write() {
                    match this.conn.write_tls(&mut this.io) {
                        Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            this.io.park_waker(cx);
                            return Poll::Pending;
                        }
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                }
            }
            Poll::Ready(Ok(()))
        })
        .await
    }

    pub async fn shutdown(&mut self) -> io::Result<()> {
        self.conn.send_close_notify();
        poll_fn(|cx| {
            let this = &mut *self;
            while this.conn.wants_write() {
                match this.conn.write_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }
            Poll::Ready(Ok(()))
        })
        .await
    }

    fn poll_handshake(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self;
        while this.conn.is_handshaking() {
            while this.conn.wants_write() {
                match this.conn.write_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }

            if this.conn.wants_read() {
                match this.conn.read_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::UnexpectedEof))),
                    Ok(_) => {
                        if let Err(e) = this.conn.process_new_packets() {
                            return Poll::Ready(Err(io::Error::new(io::ErrorKind::InvalidData, e)));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }
        }

        flush_client_tls(&mut this.conn, &mut this.io, cx)
    }
}

pub struct RtlsStream {
    io: TcpStream,
    conn: ServerConnection,
}

impl RtlsStream {
    pub async fn accept(io: TcpStream, config: Arc<ServerConfig>) -> io::Result<Self> {
        let conn =
            ServerConnection::new(config).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut stream = Self { io, conn };
        poll_fn(|cx| stream.poll_handshake(cx)).await?;
        Ok(stream)
    }

    pub fn is_h2(&self) -> bool {
        self.conn.alpn_protocol() == Some(b"h2")
    }

    pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        poll_fn(|cx| {
            let this = &mut *self;
            loop {
                match this.conn.reader().read(buf) {
                    Ok(n) => return Poll::Ready(Ok(n)),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Poll::Ready(Err(e)),
                }

                while this.conn.wants_write() {
                    match this.conn.write_tls(&mut this.io) {
                        Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            this.io.park_waker(cx);
                            return Poll::Pending;
                        }
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                }

                match this.conn.read_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Ok(0)),
                    Ok(_) => {
                        if let Err(e) = this.conn.process_new_packets() {
                            return Poll::Ready(Err(io::Error::new(io::ErrorKind::InvalidData, e)));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }
        })
        .await
    }

    pub async fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        poll_fn(|cx| {
            let this = &mut *self;
            while !buf.is_empty() {
                match this.conn.writer().write(buf) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(n) => buf = &buf[n..],
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock && this.conn.wants_write() => {}
                    Err(e) => return Poll::Ready(Err(e)),
                }

                while this.conn.wants_write() {
                    match this.conn.write_tls(&mut this.io) {
                        Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            this.io.park_waker(cx);
                            return Poll::Pending;
                        }
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                }
            }
            Poll::Ready(Ok(()))
        })
        .await
    }

    pub async fn shutdown(&mut self) -> io::Result<()> {
        self.conn.send_close_notify();
        poll_fn(|cx| {
            let this = &mut *self;
            while this.conn.wants_write() {
                match this.conn.write_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }
            Poll::Ready(Ok(()))
        })
        .await
    }

    fn poll_handshake(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self;
        while this.conn.is_handshaking() {
            while this.conn.wants_write() {
                match this.conn.write_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }

            if this.conn.wants_read() {
                match this.conn.read_tls(&mut this.io) {
                    Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::UnexpectedEof))),
                    Ok(_) => {
                        if let Err(e) = this.conn.process_new_packets() {
                            return Poll::Ready(Err(io::Error::new(io::ErrorKind::InvalidData, e)));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        this.io.park_waker(cx);
                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }
        }

        flush_server_tls(&mut this.conn, &mut this.io, cx)
    }
}

fn flush_client_tls(
    conn: &mut ClientConnection,
    io: &mut TcpStream,
    cx: &mut Context<'_>,
) -> Poll<io::Result<()>> {
    while conn.wants_write() {
        match conn.write_tls(io) {
            Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                io.park_waker(cx);
                return Poll::Pending;
            }
            Err(e) => return Poll::Ready(Err(e)),
        }
    }
    Poll::Ready(Ok(()))
}

fn flush_server_tls(
    conn: &mut ServerConnection,
    io: &mut TcpStream,
    cx: &mut Context<'_>,
) -> Poll<io::Result<()>> {
    while conn.wants_write() {
        match conn.write_tls(io) {
            Ok(0) => return Poll::Ready(Err(io::Error::from(io::ErrorKind::WriteZero))),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                io.park_waker(cx);
                return Poll::Pending;
            }
            Err(e) => return Poll::Ready(Err(e)),
        }
    }
    Poll::Ready(Ok(()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_client_config_builds() {
        let _config = super::TlsClientConfig::default();
        let _config = super::default_client_config();
    }
}
