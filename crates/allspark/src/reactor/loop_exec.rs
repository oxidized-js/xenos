use super::context::{CoreContext, CURRENT_CORE, WAKER_TOKEN};
use crate::sys::{self, Event, Poller};
use crate::waker::{create_local_waker, pop_ready, push_ready};
use std::cmp::Reverse;
use std::future::Future;
use std::io;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::task::Context;
use std::time::Instant;

#[inline]
fn drain_ready_tasks(core: &Rc<CoreContext>, root_idx: Option<usize>) -> bool {
	if crate::signal::is_shutting_down() {
		crate::signal::wake_local_shutdown();
	}

	let mut root_woken = false;

	if core.has_remote.swap(false, Ordering::Acquire) {
		let mut remote = core.remote_ready.lock().unwrap();
		while let Some(idx) = remote.pop_front() {
			push_ready(idx);
		}
	}

	while let Some(idx) = pop_ready() {
		if Some(idx) == root_idx {
			root_woken = true;
			continue;
		}
		let task = core.tasks.borrow_mut().get_mut(idx).map(|t| (t.future.get(), t.waker.clone()));
		if let Some((ptr, waker)) = task {
			let mut cx = Context::from_waker(&waker);
			let is_ready = unsafe { (*ptr).as_mut().poll(&mut cx).is_ready() };
			if is_ready {
				core.tasks.borrow_mut().remove(idx);
			}
		}
	}
	root_woken
}

fn drive_once(events: &mut Vec<Event>, core: &Rc<CoreContext>, root_idx: Option<usize>) -> io::Result<()> {
	if drain_ready_tasks(core, root_idx) {
		return Ok(());
	}

	let timeout = core
		.timers
		.borrow()
		.peek()
		.map(|Reverse(entry)| entry.deadline.saturating_duration_since(Instant::now()));

	core.poller.poll(events, timeout)?;

	if !core.timers.borrow().is_empty() {
		let now = Instant::now();
		let mut timers = core.timers.borrow_mut();
		while let Some(Reverse(top)) = timers.peek() {
			if top.deadline <= now {
				top.waker.wake_by_ref();
				timers.pop();
			} else {
				break;
			}
		}
	}

	let mut wakers = core.io_wakers.borrow_mut();
	for ev in events.iter() {
		if ev.token == WAKER_TOKEN {
			core.poller.drain_wake();
			continue;
		}
		if let Some(slot) = wakers.get_mut(ev.token) {
			if ev.readable {
				if let Some(w) = slot.read.take() {
					w.wake();
				}
			}
			if ev.writable {
				if let Some(w) = slot.write.take() {
					w.wake();
				}
			}
		}
	}
	drop(wakers);

	let _ = drain_ready_tasks(core, root_idx);
	Ok(())
}

pub(super) fn run_loop<F: Future>(fut: F, keep_alive: bool) -> F::Output {
	sys::ignore_sigpipe();
	let poller = Poller::new(WAKER_TOKEN).expect("failed to create OS poller");
	let core = CoreContext::new(poller);

	CURRENT_CORE.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&core)));

	let mut root_fut = Some(Box::pin(fut));
	let mut events = Vec::with_capacity(1024);
	let root_idx = usize::MAX - 1;
	let root_waker = create_local_waker(root_idx);

	loop {
		if let Some(fut) = root_fut.as_mut() {
			let mut cx = Context::from_waker(&root_waker);
			if let std::task::Poll::Ready(out) = fut.as_mut().poll(&mut cx) {
				root_fut = None;
				if !keep_alive {
					core.tasks.borrow_mut().clear();
					CURRENT_CORE.with(|cell| *cell.borrow_mut() = None);
					return out;
				}
			}
		}
		drive_once(&mut events, &core, Some(root_idx)).expect("reactor poll failed");
	}
}
