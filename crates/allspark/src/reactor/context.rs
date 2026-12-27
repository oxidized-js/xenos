use crate::slab::TaskSlab;
use crate::sys::Poller;
use crate::timer::TimerEntry;
use std::cell::{RefCell, UnsafeCell};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::future::Future;
use std::io;
use std::os::fd::RawFd;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

pub(crate) const WAKER_TOKEN: usize = usize::MAX;
pub(crate) type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;

pub(crate) struct Task {
	pub(crate) future: UnsafeCell<LocalFuture>,
	pub(crate) waker: Waker,
}

#[derive(Default)]
pub(crate) struct IoWakers {
	pub(crate) read: Option<Waker>,
	pub(crate) write: Option<Waker>,
}

pub(crate) struct CoreContext {
	pub(crate) poller: Poller,
	pub(crate) tasks: RefCell<TaskSlab<Task>>,
	pub(crate) io_wakers: RefCell<TaskSlab<IoWakers>>,
	pub(crate) timers: RefCell<BinaryHeap<Reverse<TimerEntry>>>,
	pub(crate) has_remote: Arc<AtomicBool>,
	pub(crate) remote_ready: Arc<Mutex<VecDeque<usize>>>,
}

impl CoreContext {
	pub(crate) fn new(poller: Poller) -> Rc<Self> {
		Rc::new(Self {
			poller,
			tasks: RefCell::new(TaskSlab::with_capacity(4096)),
			io_wakers: RefCell::new(TaskSlab::with_capacity(4096)),
			timers: RefCell::new(BinaryHeap::new()),
			has_remote: Arc::new(AtomicBool::new(false)),
			remote_ready: Arc::new(Mutex::new(VecDeque::with_capacity(64))),
		})
	}

	#[inline]
	pub(crate) async fn poll_read<T>(
		token: usize,
		mut read: impl FnMut() -> io::Result<T>,
	) -> io::Result<T> {
		std::future::poll_fn(|cx| match read() {
			Ok(value) => Poll::Ready(Ok(value)),
			Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
				with_core(|core| core.park_read(token, cx.waker()));
				Poll::Pending
			}
			Err(error) => Poll::Ready(Err(error)),
		})
		.await
	}

	#[inline]
	pub(crate) fn register_io(&self, fd: RawFd) -> io::Result<usize> {
		let token = self.io_wakers.borrow_mut().insert(IoWakers::default());
		if let Err(e) = self.poller.register(fd, token) {
			self.io_wakers.borrow_mut().remove(token);
			return Err(e);
		}
		Ok(token)
	}

	#[inline]
	pub(crate) fn park_read(&self, token: usize, waker: &Waker) {
		if let Some(slot) = self.io_wakers.borrow_mut().get_mut(token) {
			slot.read = Some(waker.clone());
		}
	}

	#[inline]
	pub(crate) fn park_write(&self, token: usize, waker: &Waker) {
		if let Some(slot) = self.io_wakers.borrow_mut().get_mut(token) {
			slot.write = Some(waker.clone());
		}
	}

	#[inline]
	pub(crate) fn free_io(&self, token: usize) {
		self.io_wakers.borrow_mut().remove(token);
	}
}

impl Drop for CoreContext {
	fn drop(&mut self) {
		self.poller.close();
	}
}

thread_local! {
    pub(crate) static CURRENT_CORE: RefCell<Option<Rc<CoreContext>>> = const { RefCell::new(None) };
}

#[inline]
pub(crate) fn with_core<F, R>(f: F) -> R
where
	F: FnOnce(&Rc<CoreContext>) -> R,
{
	CURRENT_CORE.with(|cell| {
		let core = cell.borrow().as_ref().expect("called outside allspark worker/block_on").clone();
		f(&core)
	})
}

#[inline]
pub(crate) fn try_with_core<F, R>(f: F) -> Option<R>
where
	F: FnOnce(&Rc<CoreContext>) -> R,
{
	CURRENT_CORE
		.try_with(|cell| cell.borrow().as_ref().cloned().map(|core| f(&core)))
		.ok()
		.flatten()
}
