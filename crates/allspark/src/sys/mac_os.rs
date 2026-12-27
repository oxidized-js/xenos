use super::Event;
use std::io;
use std::os::fd::RawFd;
use std::time::Duration;

#[derive(Clone, Copy)]
pub(crate) struct Poller {
	kq: RawFd,
	wake_token: usize,
}

impl Poller {
	pub(crate) fn new(wake_token: usize) -> io::Result<Self> {
		let kq = unsafe { libc::kqueue() };
		if kq < 0 {
			return Err(io::Error::last_os_error());
		}
		let mut ev: libc::kevent = unsafe { std::mem::zeroed() };
		ev.ident = wake_token;
		ev.filter = libc::EVFILT_USER;
		ev.flags = libc::EV_ADD | libc::EV_CLEAR;
		ev.udata = wake_token as *mut libc::c_void;

		if unsafe { libc::kevent(kq, &ev, 1, std::ptr::null_mut(), 0, std::ptr::null()) } < 0 {
			unsafe { libc::close(kq); }
			return Err(io::Error::last_os_error());
		}
		Ok(Self { kq, wake_token })
	}

	pub(crate) fn close(&self) {
		unsafe { libc::close(self.kq); }
	}

	pub(crate) fn register(&self, fd: RawFd, token: usize) -> io::Result<()> {
		let mut changes: [libc::kevent; 2] = unsafe { std::mem::zeroed() };
		changes[0].ident = fd as usize;
		changes[0].filter = libc::EVFILT_READ;
		changes[0].flags = libc::EV_ADD | libc::EV_CLEAR;
		changes[0].udata = token as *mut libc::c_void;

		changes[1].ident = fd as usize;
		changes[1].filter = libc::EVFILT_WRITE;
		changes[1].flags = libc::EV_ADD | libc::EV_CLEAR;
		changes[1].udata = token as *mut libc::c_void;

		if unsafe { libc::kevent(self.kq, changes.as_ptr(), 2, std::ptr::null_mut(), 0, std::ptr::null()) } < 0 {
			Err(io::Error::last_os_error())
		} else {
			Ok(())
		}
	}

	#[inline]
	pub(crate) fn wake(&self) {
		let mut ev: libc::kevent = unsafe { std::mem::zeroed() };
		ev.ident = self.wake_token;
		ev.filter = libc::EVFILT_USER;
		ev.fflags = libc::NOTE_TRIGGER;
		ev.udata = self.wake_token as *mut libc::c_void;
		unsafe { libc::kevent(self.kq, &ev, 1, std::ptr::null_mut(), 0, std::ptr::null()); }
	}

	#[inline]
	pub(crate) fn drain_wake(&self) {}

	pub(crate) fn poll(&self, out: &mut Vec<Event>, timeout: Option<Duration>) -> io::Result<()> {
		out.clear();
		let mut raw: [libc::kevent; 1024] = unsafe { std::mem::zeroed() };
		let ts = timeout.map(|d| libc::timespec {
			tv_sec: d.as_secs() as libc::time_t,
			tv_nsec: d.subsec_nanos() as libc::c_long,
		});
		let ts_ptr = ts.as_ref().map(|t| t as *const _).unwrap_or(std::ptr::null());
		let n = unsafe { libc::kevent(self.kq, std::ptr::null(), 0, raw.as_mut_ptr(), raw.len() as i32, ts_ptr) };

		if n < 0 {
			let err = io::Error::last_os_error();
			return if err.kind() == io::ErrorKind::Interrupted { Ok(()) } else { Err(err) };
		}

		for ev in &raw[..n as usize] {
			let eof = (ev.flags & libc::EV_EOF) != 0;

			out.push(Event {
				token: ev.udata as usize,
				readable: ev.filter == libc::EVFILT_READ || ev.filter == libc::EVFILT_USER || eof,
				writable: ev.filter == libc::EVFILT_WRITE || eof,
			});
		}
		Ok(())
	}
}

#[inline]
pub(crate) fn accept_nonblocking(listener_fd: RawFd) -> io::Result<RawFd> {
	let fd = unsafe { libc::accept(listener_fd, std::ptr::null_mut(), std::ptr::null_mut()) };
	if fd < 0 {
		return Err(io::Error::last_os_error());
	}
	unsafe {
		let flags = libc::fcntl(fd, libc::F_GETFL);
		libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
		libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
	}
	Ok(fd)
}

pub(crate) fn pin_to_core(_core_id: usize) {}
