use std::future::poll_fn;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::task::{Context, Poll};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection};

use crate::io::MioIo;

/// Builds a client configuration using Mozilla's WebPKI root certificates.

pub fn default_client_config() -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();

    roots.extend(
        webpki_roots::TLS_SERVER_ROOTS
            .iter()
            .cloned(),
    );

    let mut config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();

    config.alpn_protocols = vec![b"http/1.1".to_vec()];

    Arc::new(config)
}

/// Async TLS client stream layered over `allspark::MioIo`.

pub struct TlsStream {
    io: MioIo,
    conn: ClientConnection,
}

impl TlsStream {
    /// Performs the TLS client handshake over an established `MioIo` TCP stream.

    pub async fn connect(
        io: MioIo,
        server_name: &str,
        config: Arc<ClientConfig>,
    ) -> io::Result<Self> {
        let owned_name = ServerName::try_from(server_name.to_owned())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid TLS server name"))?;

        let conn = ClientConnection::new(config, owned_name)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let mut stream = Self { io, conn };

        stream
            .handshake()
            .await?;

        Ok(stream)
    }

    pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        poll_fn(|cx| {
            loop {
                match self
                    .conn
                    .reader()
                    .read(buf)
                {
                    Ok(n) => return Poll::Ready(Ok(n)),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Poll::Ready(Err(e)),
                }

                while self
                    .conn
                    .wants_write()
                {
                    match self.flush_tls_step() {
                        Ok(0) => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            self.io
                                .park_waker(cx);

                            return Poll::Pending;
                        }
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                }

                match self.read_tls_step() {
                    Ok(0) => return Poll::Ready(Ok(0)),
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
        })
        .await
    }

    pub async fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        while !buf.is_empty() {
            let n = match self
                .conn
                .writer()
                .write(buf)
            {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if !self
                        .conn
                        .wants_write()
                    {
                        return Err(error);
                    }

                    self.flush_tls()
                        .await?;

                    continue;
                }
                Err(error) => return Err(error),
            };

            buf = &buf[n..];

            self.flush_tls()
                .await?;
        }

        Ok(())
    }

    pub async fn shutdown(&mut self) -> io::Result<()> {
        self.conn
            .send_close_notify();

        self.flush_tls()
            .await
    }

    async fn handshake(&mut self) -> io::Result<()> {
        poll_fn(|cx| self.poll_handshake(cx)).await
    }

    fn poll_handshake(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        loop {
            while self
                .conn
                .wants_write()
            {
                match self.flush_tls_step() {
                    Ok(0) => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        self.io
                            .park_waker(cx);

                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }

            if !self
                .conn
                .is_handshaking()
            {
                return Poll::Ready(Ok(()));
            }

            if self
                .conn
                .wants_read()
            {
                match self.read_tls_step() {
                    Ok(0) => {
                        return Poll::Ready(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "TLS handshake EOF",
                        )));
                    }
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
            else {
                self.io
                    .park_waker(cx);

                return Poll::Pending;
            }
        }
    }

    fn flush_tls_step(&mut self) -> io::Result<usize> {
        struct SyncWriter<'a>(&'a mut MioIo);

        impl Write for SyncWriter<'_> {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0
                    .write(buf)
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        self.conn
            .write_tls(&mut SyncWriter(&mut self.io))
    }

    fn read_tls_step(&mut self) -> io::Result<usize> {
        struct SyncReader<'a>(&'a mut MioIo);

        impl Read for SyncReader<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.0
                    .try_read(buf)
            }
        }

        self.conn
            .read_tls(&mut SyncReader(&mut self.io))
    }

    async fn flush_tls(&mut self) -> io::Result<()> {
        poll_fn(|cx| {
            while self
                .conn
                .wants_write()
            {
                match self.flush_tls_step() {
                    Ok(0) => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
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
        })
        .await
    }
}

/// Async TLS server stream layered over `allspark::MioIo`.
pub struct RtlsStream {
    io: MioIo,
    conn: ServerConnection,
}

impl RtlsStream {
    /// Performs the TLS server handshake over an accepted `MioIo` TCP stream.
    pub async fn accept(io: MioIo, config: Arc<ServerConfig>) -> io::Result<Self> {
        let conn = ServerConnection::new(config)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let mut stream = Self { io, conn };

        stream
            .handshake()
            .await?;

        Ok(stream)
    }

    async fn handshake(&mut self) -> io::Result<()> {
        poll_fn(|cx| self.poll_handshake(cx)).await
    }

    fn poll_handshake(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        loop {
            while self
                .conn
                .wants_write()
            {
                match self.flush_tls_step() {
                    Ok(0) => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        self.io
                            .park_waker(cx);

                        return Poll::Pending;
                    }
                    Err(e) => return Poll::Ready(Err(e)),
                }
            }

            if !self
                .conn
                .is_handshaking()
            {
                return Poll::Ready(Ok(()));
            }

            if self
                .conn
                .wants_read()
            {
                match self.read_tls_step() {
                    Ok(0) => {
                        return Poll::Ready(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "TLS handshake EOF",
                        )));
                    }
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
            else {
                self.io
                    .park_waker(cx);
                return Poll::Pending;
            }
        }
    }

    fn flush_tls_step(&mut self) -> io::Result<usize> {
        struct SyncWriter<'a>(&'a mut MioIo);

        impl Write for SyncWriter<'_> {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0
                    .write(buf)
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        self.conn
            .write_tls(&mut SyncWriter(&mut self.io))
    }

    fn read_tls_step(&mut self) -> io::Result<usize> {
        struct SyncReader<'a>(&'a mut MioIo);

        impl Read for SyncReader<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.0
                    .try_read(buf)
            }
        }

        self.conn
            .read_tls(&mut SyncReader(&mut self.io))
    }

    pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        poll_fn(|cx| {
            loop {
                match self
                    .conn
                    .reader()
                    .read(buf)
                {
                    Ok(n) => return Poll::Ready(Ok(n)),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Poll::Ready(Err(e)),
                }

                while self
                    .conn
                    .wants_write()
                {
                    match self.flush_tls_step() {
                        Ok(0) => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            self.io
                                .park_waker(cx);

                            return Poll::Pending;
                        }
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                }

                match self.read_tls_step() {
                    Ok(0) => return Poll::Ready(Ok(0)),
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
        })
        .await
    }

    pub async fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        while !buf.is_empty() {
            let n = match self
                .conn
                .writer()
                .write(buf)
            {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if !self
                        .conn
                        .wants_write()
                    {
                        return Err(error);
                    }

                    self.flush_tls()
                        .await?;

                    continue;
                }
                Err(error) => return Err(error),
            };

            buf = &buf[n..];

            self.flush_tls()
                .await?;
        }

        Ok(())
    }

    pub async fn shutdown(&mut self) -> io::Result<()> {
        self.conn
            .send_close_notify();

        self.flush_tls()
            .await
    }

    async fn flush_tls(&mut self) -> io::Result<()> {
        poll_fn(|cx| {
            while self
                .conn
                .wants_write()
            {
                match self.flush_tls_step() {
                    Ok(0) => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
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
        })
        .await
    }
}
