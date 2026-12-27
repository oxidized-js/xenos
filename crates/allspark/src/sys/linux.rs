//! Defines a Linux based poller
//!
//! References:
//! - https://web.stanford.edu/class/archive/cs/cs110/cs110.1206/lectures/19-slides.pdf
//! - https://man7.org/linux/man-pages/man7/epoll.7.html

use super::Event;

use std::io;
use std::os::fd::RawFd;
use std::time::Duration;

#[derive(Clone, Copy)]
pub(crate) struct Poller {
	epfd: RawFd,
	wake_fd: RawFd,
}

impl Poller {
	pub(crate) fn new(wake_token: usize) -> io::Result<Self> {
		let epfd = unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) };
		if epfd < 0 {
			return Err(io::Error::last_os_error());
		}

		let wake_fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
		if wake_fd < 0 {
			unsafe { libc::close(epfd); }
			return Err(io::Error::last_os_error());
		}

		let mut ev = libc::epoll_event {
			events: (libc::EPOLLIN | libc::EPOLLET) as u32,
			u64: wake_token as u64,
		};

		if unsafe { libc::epoll_ctl(epfd, libc::EPOLL_CTL_ADD, wake_fd, &mut ev) } < 0 {
			unsafe {
				libc::close(wake_fd);
				libc::close(epfd)
			}
			return Err(io::Error::last_os_error());
		}
		Ok(Self { epfd, wake_fd })
	}

	/// Closes the waker's fd
	pub(crate) fn close(&self) {
		unsafe {
			libc::close(self.wake_fd);
			libc::close(self.epfd);
		}
	}

	/// Register for specific [`events`](https://man7.org/linux/man-pages/man7/epoll.7.html)
	/// - `EPOLLIN`:  The file is available for reading
	/// - `EPOLLOUT`: The file is available for writing
	/// - `EPOLL_CTL_ADD`:
	/// - `EPOLLET`: This sets the file descriptor to be "edge triggered", meaning that events
	/// are delivered when there is a change on the descriptor (e.g., there is data to be
	/// read).
	///
	pub(crate) fn register(&self, fd: RawFd, token: usize) -> io::Result<()> {
		// Ask the kernel for specific events
		let mut ev = libc::poll_event {
			// We are interested in
			events: (libc::EPOLLIN | libc::EPOLLOUT | libc::EPOLLRDHUP | libc::EPOLL_CTL_ADD | libc::EPOLLET) as u32,
			u64: token as u64,
		};

		if unsafe { libc::epoll_ctl(self.epfd, libc::EPOLL_CTL_ADD, fd, &mut ev) } < 0 {
			Err(io::Error::last_os_error())
		} else {
			Ok(())
		}
	}

	#[inline]
	pub(crate) fn wake(&self) {
		let val: u64 = 1;
		unsafe { libc::write(self.wake_fd, &val as *const _ as *const _, 8); }
	}

	#[inline]
	pub(crate) fn drain_wake(&self) {
		let mut val: u64 = 0;
		unsafe { libc::read(self.wake_fd, &mut val as *mut _ as *mut _, 8); }
	}
	pub(crate) fn poll(&self, out: &mut Vec<Event>, timeout: Option<Duration>) -> io::Result<()> {
		out.clear();
		let mut raw = [libc::epoll_event { events: 0, u64: 0 }; 1024];

		let ms = timeout.map(|d| d.as_millis().min(i32::MAX as u128) as i32).unwrap_or(-1);

		let n = unsafe { libc::epoll_wait(self.epfd, raw.as_mut_ptr(), raw.len() as i32, ms) };

		if n < 0 {
			let err = io::Error::last_os_error();
			return if err.kind() == io::ErrorKind::Interrupted { Ok(()) } else { Err(err) };
		}

		// Loop through the current events
		for ev in &raw[..n as usize] {
			let f = ev.events as i32;
			let err = (f & (libc::EPOLLHUP | libc::EPOLLERR | libc::EPOLLRDHUP)) != 0;

			out.push(Event {
				token: ev.u64 as usize,
				readable: (f & libc::EPOLLIN) != 0 || err,
				writable: (f & libc::EPOLLOUT) != 0 || err,
			});
		}
		Ok(())
	}

	#[inline]
	pub(crate) fn accept_nonblocking(listener_fd: RawFd) -> io::Result<RawFd> {
		let fd = unsafe {
			libc::accept4(listener_fd, std::ptr::null_mut(), std::ptr::null_mut(), libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC)
		};
		if fd < 0 { Err(io::Error::last_os_error()) } else { Ok(fd) }
	}

	pub(crate) fn pin_to_core(core_id: usize) {
		unsafe {
			let mut set: libc::cpu_set_t = std::mem::zeroed();
			libc::CPU_ZERO(&mut set);
			libc::CPU_SET(core_id, &mut set);
			libc::pthread_setaffinity_np(libc::pthread_self(), std::mem::size_of::<libc::cpu_set_t>(), &set);
		}
	}
}



