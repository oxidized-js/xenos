//! Handles platform routing and common socket setup (SO_REUSEADDR, SO_REUSEPORT, ignoring SIGPIPE
//! Common flags
//! -


use std::io;
use std::mem::zeroed;
use std::net::SocketAddr;
use std::os::fd::{RawFd};

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub(crate) use linux::{accept_nonblocking, pin_to_core, Poller};

#[cfg(target_os = "macos")]
mod mac_os;

#[cfg(target_os = "macos")]
pub(crate) use mac_os::{accept_nonblocking, pin_to_core, Poller};

#[derive(Copy, Clone)]
pub(crate) struct Event {
	pub token: usize,
	pub readable: bool,
	pub writable: bool,
}

#[inline]
pub(crate) fn ignore_sigpipe() {
	// Safety: Kills the macOS SIGPIPE crash globally without needing setsockopt(SO_NOSIGPIPE) on every single accepted socket.
	unsafe {libc::signal(libc::SIGPIPE, libc::SIG_IGN);}
}

pub(crate) fn set_tcp_nodelay(fd: RawFd) {
	let opt: libc::c_int = 1;
	// Safety: We need to access the underlying C libraries directly
	unsafe {
		libc::setsockopt(
			fd,
			// Set the IP prototype to TCP
			libc::IPPROTO_TCP,
			// Set the no_delay flag
			libc::TCP_NODELAY,
			&opt as *const _ as *const libc::c_void,
			size_of::<libc::c_int>() as libc::socklen_t
		);
	}
}

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddrV4, SocketAddrV6};

pub(crate) fn sockaddr_to_std(storage: &libc::sockaddr_storage) -> io::Result<SocketAddr> {
	match storage.ss_family as i32 {
		libc::AF_INET => {
			let sa = unsafe { &*(storage as *const _ as *const libc::sockaddr_in) };
			let ip = Ipv4Addr::from(sa.sin_addr.s_addr.to_ne_bytes());
			Ok(SocketAddr::V4(SocketAddrV4::new(ip, u16::from_be(sa.sin_port))))
		}
		libc::AF_INET6 => {
			let sa = unsafe { &*(storage as *const _ as *const libc::sockaddr_in6) };
			let ip = Ipv6Addr::from(sa.sin6_addr.s6_addr);
			Ok(SocketAddr::V6(SocketAddrV6::new(
				ip,
				u16::from_be(sa.sin6_port),
				sa.sin6_flowinfo,
				sa.sin6_scope_id,
			)))
		}
		_ => Err(io::Error::new(io::ErrorKind::InvalidData, "unknown address family")),
	}
}

pub(crate) fn std_to_sockaddr(addr: SocketAddr) -> (libc::sockaddr_storage, libc::socklen_t) {
	let mut storage: libc::sockaddr_storage = unsafe {zeroed() };
	match addr {
		SocketAddr::V4(v4) => {
			let sa = unsafe { &mut *(&mut storage as *mut _ as *mut libc::sockaddr_in) };
			#[cfg(target_os = "macos")]
			{ sa.sin_len = size_of::<libc::sockaddr_in>() as u8; }
			sa.sin_family = libc::AF_INET as libc::sa_family_t;
			sa.sin_port = v4.port().to_be();
			sa.sin_addr.s_addr = u32::from_ne_bytes(v4.ip().octets());
			(storage, size_of::<libc::sockaddr_in>() as libc::socklen_t)
		}
		SocketAddr::V6(v6) => {
			let sa = unsafe { &mut *(&mut storage as *mut _ as *mut libc::sockaddr_in6) };
			#[cfg(target_os = "macos")]
			{ sa.sin6_len = size_of::<libc::sockaddr_in6>() as u8; }
			sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
			sa.sin6_port = v6.port().to_be();
			sa.sin6_flowinfo = v6.flowinfo();
			sa.sin6_addr.s6_addr = v6.ip().octets();
			sa.sin6_scope_id = v6.scope_id();
			(storage, size_of::<libc::sockaddr_in6>() as libc::socklen_t)
		}
	}
}

/// Bind to the raw socket
pub(crate) fn bind_socket(addr: SocketAddr, sock_type: libc::c_int, reuse_port: bool) -> io::Result<RawFd> {
	// The internet socket address type, either IPv4 or IPv6
	let domain = match addr {
		// Set to IPv4
		SocketAddr::V4(_) => libc::AF_INET,
		// Set to Ipv6
		SocketAddr::V6(_) => libc::AF_INET6
	};

	#[cfg(target_os = "linux")]
	let fd = unsafe { libc::socket(domain, sock_type | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC, 0)};

	#[cfg(target_os = "macos")]
	// Get and bind to a socket
	let fd = unsafe {
		let fd = libc::socket(domain, sock_type, 0);
		if fd >= 0 {
			// Get the current flags (properties) of the file descriptor
			// This must be called first to ensure the OS kernel "recognizes" a value
			let flags = libc::fcntl(fd, libc::F_GETFL);
			// 1. Pass in the current file descriptor (fd)
			// 2. Set the fd's status to 0
			// 3. Pass in the current access mode or enable non-blocking io on the fd
			// meaning an open() for reading-only will immediately return
			libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
			// Clear the fd so it is not shared between processes
			libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
		}
		fd
	};

	if fd < 0 {
		return Err(io::Error::last_os_error())
	}

	// Safety: We need direct access to the network socket
	unsafe {
		let opt: libc::c_int = 1;
		// Set the REUSEADDR flag to avoid "address in use" errors
		libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_REUSEADDR, &opt as *const _ as *const libc::c_void, 4);

		if reuse_port {
			// Set the REUSEPORT flag to avoid "port in use" errors
			libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_REUSEPORT, &opt as *const _ as *const libc::c_void, 4);
		}

		let res = match addr {
			// Provide "hints"
			SocketAddr::V4(v4) => {
				// Safety: Memory MUST be manually zeroed out before interacting with the socket
				let mut socket_addr: libc::sockaddr_in = unsafe {zeroed()};

				#[cfg(target_os = "macos")]
				// Get the size off the socket address
				{ socket_addr.sin_len = size_of::<libc::sockaddr_in>() as u8; }

				// Set the address domain to IPv4
				socket_addr.sin_family = libc::AF_INET as libc::sa_family_t;

				// Define the listening port
				socket_addr.sin_port = v4.port().to_be();

				socket_addr.sin_addr.s_addr = u32::from_ne_bytes(v4.ip().octets());

				// Safety: Directly bind to the underlying socket
				unsafe { libc::bind(fd, &socket_addr as *const _ as *const _, size_of::<libc::sockaddr_in>() as u32)}
			}

			SocketAddr::V6(v6) => {
				// Safety: Memory MUST be manually zeroed out
				let mut sa: libc::sockaddr_in6 = unsafe {zeroed()};
				#[cfg(target_os = "macos")]
				// Get the size off the socket address
				{ sa.sin6_len = size_of::<libc::sockaddr_in6>() as u8; }

				// Set the address domain to IPv4
				sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
				// Define the listening port
				sa.sin6_port = v6.port().to_be();

				sa.sin6_flowinfo = v6.flowinfo();

				sa.sin6_scope_id = v6.scope_id();

				// Safety: Directly bind to the underlying socket
				unsafe { libc::bind(fd, &sa as *const _ as *const _, size_of::<libc::sockaddr_in6>() as u32) }
			}
		};
		if res < 0 {
			let err = io::Error::last_os_error();
			// Safety: Close the handle to the file descriptor
			unsafe {libc::close(fd);}
			return Err(err)
		}
		Ok(fd)
	}

}