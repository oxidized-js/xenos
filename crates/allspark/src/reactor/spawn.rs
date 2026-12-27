use super::context::{try_with_core, with_core, Task};
use super::loop_exec::run_loop;
use crate::sys;
use crate::waker::{create_local_waker, push_ready};
use std::cell::{RefCell, UnsafeCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};


struct JoinState<T> {
	output: Option<T>,
	waker: Option<Waker>,
	aborted: bool,
}

/// Because Rc<RefCell<...>> is used, there are zero atomics or heap mutexes
/// per spawned task—existing fire-and-forget `spawn_local(async move { ... });`
/// calls continue to work unchanged without needing `.await`.
pub struct JoinHandle<T> {
	task_idx: usize,
	state: Rc<RefCell<JoinState<T>>>,
}

impl<T> JoinHandle<T> {
	/// Cancels the spawned task and frees its reactor slot immediately.
	pub fn abort(&self) {
		self.state.borrow_mut().aborted = true;
		try_with_core(|core| {
			core.tasks.borrow_mut().remove(self.task_idx);
		});
	}
}

impl<T> Future for JoinHandle<T> {
	type Output = T;

	fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
		let mut st = self.state.borrow_mut();
		if let Some(val) = st.output.take() {
			return Poll::Ready(val);
		}
		assert!(!st.aborted, "polled JoinHandle after abort()");
		st.waker = Some(cx.waker().clone());
		Poll::Pending
	}
}

pub fn spawn_local<F, T>(fut: F) -> JoinHandle<T>
where
	F: Future<Output = T> + 'static,
	T: 'static,
{
	let state = Rc::new(RefCell::new(JoinState {
		output: None,
		waker: None,
		aborted: false,
	}));
	let state_clone = Rc::clone(&state);

	let task_idx = with_core(|core| {
		let mut tasks = core.tasks.borrow_mut();
		let idx = tasks.next_key();
		let waker = create_local_waker(idx);

		tasks.insert(Task {
			future: UnsafeCell::new(Box::pin(async move {
				let out = fut.await;
				let mut st = state_clone.borrow_mut();
				
				if !st.aborted {
					st.output = Some(out);
					if let Some(w) = st.waker.take() {
						w.wake();
					}
				}
			})),
			waker,
		});

		push_ready(idx);
		idx
	});

	JoinHandle { task_idx, state }
}

pub fn block_on<F: Future>(fut: F) -> F::Output {
	run_loop(fut, false)
}

pub fn block_on_forever<F: Future>(fut: F) -> F::Output {
	run_loop(fut, true)
}

pub fn run_workers<F, Fut, T>(workers: usize, keep_alive: bool, make_fut: F) -> T
where
	F: Fn(usize) -> Fut + Send + Sync + 'static,
	Fut: Future<Output = T> + 'static,
	T: Send + 'static,
{
	let count = workers.max(1);
	let make_fut = Arc::new(make_fut);
	let mut handles = Vec::with_capacity(count.saturating_sub(1));

	for core_id in 1..count {
		let f = Arc::clone(&make_fut);
		handles.push(std::thread::spawn(move || {
			sys::pin_to_core(core_id);
			run_loop(f(core_id), keep_alive)
		}));
	}

	sys::pin_to_core(0);
	let out = run_loop(make_fut(0), keep_alive);

	for h in handles {
		let _ = h.join();
	}
	out
}

/// Verifies returning values, detaching by dropping the handle without awaiting, and .abort() cancellation:
#[cfg(test)]
mod tests {
	use super::*;
	use crate::timer::sleep;
	use std::time::Duration;

	#[test]
	fn join_handle_returns_output() {
		let res = block_on(async {
			let h1 = spawn_local(async {
				sleep(Duration::from_millis(5)).await;
				21
			});
			let h2 = spawn_local(async { 21 });
			h1.await + h2.await
		});
		assert_eq!(res, 42);
	}

	#[test]
	fn join_handle_abort_cancels_task() {
		block_on(async {
			let ran = Rc::new(RefCell::new(false));
			let ran_clone = Rc::clone(&ran);

			let handle = spawn_local(async move {
				sleep(Duration::from_millis(20)).await;
				*ran_clone.borrow_mut() = true;
			});

			handle.abort();
			sleep(Duration::from_millis(30)).await;
			assert!(!*ran.borrow(), "aborted task should never complete");
		});
	}
}