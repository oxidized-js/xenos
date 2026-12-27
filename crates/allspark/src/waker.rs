use crate::sys::Poller;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Wake, Waker};
use std::thread::{self, ThreadId};

thread_local! {
    pub(crate) static LOCAL_READY: RefCell<VecDeque<usize>> = RefCell::new(VecDeque::with_capacity(4096));
}

#[inline(always)]
pub(crate) fn push_ready(task_idx: usize) {
	LOCAL_READY.with(|q| q.borrow_mut().push_back(task_idx));
}

#[inline(always)]
pub(crate) fn pop_ready() -> Option<usize> {
	LOCAL_READY.with(|q| q.borrow_mut().pop_front())
}

struct TaskWakeData {
	task_idx: usize,
	owner: ThreadId,
	has_remote: Arc<AtomicBool>,
	remote_ready: Arc<Mutex<VecDeque<usize>>>,
	poller: Poller,
}

impl Wake for TaskWakeData {
	fn wake(self: Arc<Self>) {
		self.wake_by_ref();
	}

	fn wake_by_ref(self: &Arc<Self>) {
		if thread::current().id() == self.owner {
			push_ready(self.task_idx);
		} else {
			self.remote_ready.lock().unwrap().push_back(self.task_idx);
			self.has_remote.store(true, Ordering::Release);
			self.poller.wake();
		}
	}
}

#[inline]
pub(crate) fn create_local_waker(task_idx: usize) -> Waker {
	crate::reactor::with_core(|core| {
		Waker::from(Arc::new(TaskWakeData {
			task_idx,
			owner: thread::current().id(),
			has_remote: Arc::clone(&core.has_remote),
			remote_ready: Arc::clone(&core.remote_ready),
			poller: core.poller,
		}))
	})
}
