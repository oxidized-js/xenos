//! Because POSIX signal handlers can only safely call async-signal-safe functions (libc::write to a pipe),
//! this uses a self-pipe registered with the caller's Poller—zero background threads, zero polling loops.

use std::future::poll_fn;
use crate::reactor::{try_with_core, with_core};
use std::io;
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::task::{Poll, Waker};
use allspark::sys::Poller;

static SHUTDOWN_FLAG: AtomicBool = AtomicBool::new(false);
static WORKER_POLLERS: Mutex<Vec<Poller>> = Mutex::new(Vec::new());
static SHUTDOWN_WAKERS: Mutex<Vec<Waker>> = Mutex::new(Vec::new());
static SIGNAL_INSTALLED: OnceLock<()> = OnceLock::new();
static SIGNAL_WRITE_FD: AtomicI32 = AtomicI32::new(-1);

extern "C" fn handle_sigint(_sig: libc::c_int) {
	let fd = SIGNAL_WRITE_FD.load(Ordering::Relaxed);
	if fd >= 0 {
		let byte: u8 = 1;
		unsafe { libc::write(fd, &byte as *const _ as *const _, 1); }
	}
}


extern "C" fn on_signal(_sig: libc::c_int) {
	SHUTDOWN_FLAG.store(true, Ordering::Release);
	if let Ok(pollers) = WORKER_POLLERS.try_lock() {
		for p in pollers.iter() {
			p.wake();
		}
	}
}

pub(crate) fn register_worker_poller(poller: Poller) {
	SIGNAL_INSTALLED.get_or_init(|| unsafe {
		libc::signal(libc::SIGINT, on_signal as libc::sighandler_t);
		libc::signal(libc::SIGTERM, on_signal as libc::sighandler_t);
	});
	WORKER_POLLERS.lock().unwrap().push(poller);
}

#[inline]
pub(crate) fn is_shutting_down() -> bool {
	SHUTDOWN_FLAG.load(Ordering::Acquire)
}

pub(crate) fn wake_local_shutdown() {
	if let Ok(mut wakers) = SHUTDOWN_WAKERS.try_lock() {
		for w in wakers.drain(..) {
			w.wake();
		}
	}
}

pub async fn shutdown() -> io::Result<()> {
	with_core(|c| register_worker_poller(c.poller));

	poll_fn(|cx| {
		if SHUTDOWN_FLAG.load(Ordering::Acquire) {
			return Poll::Ready(Ok(()));
		}
		SHUTDOWN_WAKERS.lock().unwrap().push(cx.waker().clone());
		// Re-check after storing waker to avoid missing a signal race
		if SHUTDOWN_FLAG.load(Ordering::Acquire) {
			Poll::Ready(Ok(()))
		}
		else {
			Poll::Pending
		}
	}).await
}


pub async fn ctrl_c() -> io::Result<()> {
	let mut fds = [0 as RawFd; 2];
	if unsafe { libc::pipe(fds.as_mut_ptr()) } < 0 {
		return Err(io::Error::last_os_error());
	}
	let (rd, wr) = (fds[0], fds[1]);

	unsafe {
		for fd in [rd, wr] {
			let fl = libc::fcntl(fd, libc::F_GETFL);
			libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
			libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
		}
	}

	SIGNAL_WRITE_FD.store(wr, Ordering::Release);
	let token = with_core(|c| c.register_io(rd))?;

	struct Guard(RawFd, RawFd, usize);
	impl Drop for Guard {
		fn drop(&mut self) {
			SIGNAL_WRITE_FD.store(-1, Ordering::Release);
			try_with_core(|c| c.free_io(self.2));
			unsafe {
				libc::close(self.0);
				libc::close(self.1);
			}
		}
	}
	let _guard = Guard(rd, wr, token);

	unsafe {
		libc::signal(libc::SIGINT, handle_sigint as libc::sighandler_t);
		libc::signal(libc::SIGTERM, handle_sigint as libc::sighandler_t);
	}

	std::future::poll_fn(|cx| {
		let mut buf = [0u8; 8];
		let n = unsafe { libc::read(rd, buf.as_mut_ptr() as *mut _, buf.len()) };

		if n > 0 {
			Poll::Ready(Ok(()))
		}
		else {
			with_core(|c| c.park_read(token, cx.waker()));
			Poll::Pending
		}
	}).await
}
