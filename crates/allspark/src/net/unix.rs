//! Uses AF_UNIX with the exact same Poller registration and accept_nonblocking path as TCP,
//! automatically unlinking the socket file path when UnixListener drop

use crate::reactor::{try_with_core, with_core};
use crate::sys;
use std::ffi::CString;
use std::io;
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::task::Poll;

fn path_to_sockaddr_un(path: &Path) -> io::Result<(libc::sockaddr_un, libc::socklen_t)> {
	let c_path = CString::new(path.as_os_str().as_bytes())
		.map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains null byte"))?;
	let bytes = c_path.as_bytes_with_nul();

	let mut sa: libc::sockaddr_un = unsafe { std::mem::zeroed() };
	if bytes.len() > sa.sun_path.len() {
		return Err(io::Error::new(io::ErrorKind::InvalidInput, "unix socket path too long"));
	}
	sa.sun_family = libc::AF_UNIX as libc::sa_family_t;
	for (dst, &src) in sa.sun_path.iter_mut().zip(bytes.iter()) {
		*dst = src as libc::c_char;
	}
	let len = (std::mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len()) as libc::socklen_t;
	Ok((sa, len))
}

fn new_unix_fd() -> io::Result<RawFd> {
	#[cfg(target_os = "linux")]
	let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC, 0) };

	#[cfg(target_os = "macos")]
	let fd = unsafe {
		let fd = libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0);
		if fd >= 0 {
			let flags = libc::fcntl(fd, libc::F_GETFL);
			libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
			libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
		}
		fd
	};

	if fd < 0 { Err(io::Error::last_os_error()) } else { Ok(fd) }
}

pub struct UnixListener {
	fd: RawFd,
	token: usize,
	path: PathBuf,
}

impl UnixListener {
	pub fn bind<P: AsRef<Path>>(path: P) -> io::Result<Self> {
		let path = path.as_ref().to_path_buf();
		let _ = std::fs::remove_file(&path);
		let (sa, len) = path_to_sockaddr_un(&path)?;
		let fd = new_unix_fd()?;

		if unsafe { libc::bind(fd, &sa as *const _ as *const _, len) } < 0
			|| unsafe { libc::listen(fd, 1024) } < 0
		{
			let err = io::Error::last_os_error();
			unsafe { libc::close(fd); }
			return Err(err);
		}

		let token = match with_core(|c| c.register_io(fd)) {
			Ok(t) => t,
			Err(e) => {
				unsafe { libc::close(fd); }
				return Err(e);
			}
		};
		Ok(Self { fd, token, path })
	}

	pub async fn accept(&self) -> io::Result<UnixStream> {
		std::future::poll_fn(|cx| -> Poll<io::Result<UnixStream>> {
			match sys::accept_nonblocking(self.fd) {
				Ok(client_fd) => match UnixStream::from_raw_fd(client_fd) {
					Ok(stream) => Poll::Ready(Ok(stream)),
					Err(e) => {
						unsafe { libc::close(client_fd); }
						Poll::Ready(Err(e))
					}
				},
				Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
					with_core(|c| c.park_read(self.token, cx.waker()));
					Poll::Pending
				}
				Err(e) => Poll::Ready(Err(e)),
			}
		})
			.await
	}
}

impl Drop for UnixListener {
	fn drop(&mut self) {
		try_with_core(|c| c.free_io(self.token));
		unsafe { libc::close(self.fd); }
		let _ = std::fs::remove_file(&self.path);
	}
}

pub struct UnixStream {
	fd: RawFd,
	token: usize,
}

impl UnixStream {
	fn from_raw_fd(fd: RawFd) -> io::Result<Self> {
		let token = with_core(|c| c.register_io(fd))?;
		Ok(Self { fd, token })
	}

	pub async fn connect<P: AsRef<Path>>(path: P) -> io::Result<Self> {
		let (sa, len) = path_to_sockaddr_un(path.as_ref())?;
		let fd = new_unix_fd()?;
		let stream = match Self::from_raw_fd(fd) {
			Ok(s) => s,
			Err(e) => {
				unsafe { libc::close(fd); }
				return Err(e);
			}
		};

		let res = unsafe { libc::connect(fd, &sa as *const _ as *const _, len) };
		if res < 0 {
			let err = io::Error::last_os_error();
			if err.raw_os_error() != Some(libc::EINPROGRESS) {
				return Err(err);
			}
		}

		std::future::poll_fn(|cx| {
			let mut so_err: libc::c_int = 0;
			let mut opt_len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
			if unsafe { libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_ERROR, &mut so_err as *mut _ as *mut _, &mut opt_len) } < 0 {
				return Poll::Ready(Err(io::Error::last_os_error()));
			}
			if so_err != 0 {
				return Poll::Ready(Err(io::Error::from_raw_os_error(so_err)));
			}
			Poll::Ready(Ok(()))
		})
			.await?;

		Ok(stream)
	}

	pub async fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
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

	pub async fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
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

impl Drop for UnixStream {
	fn drop(&mut self) {
		try_with_core(|c| c.free_io(self.token));
		unsafe { libc::close(self.fd); }
	}
}
