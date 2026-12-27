use super::SendError;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Poll, Waker};

struct LocalShared<T> {
	queue: VecDeque<T>,
	senders: usize,
	closed: bool,
	waker: Option<Waker>,
}

pub struct LocalSender<T>(Rc<RefCell<LocalShared<T>>>);
pub struct LocalReceiver<T>(Rc<RefCell<LocalShared<T>>>);

pub fn local_channel<T>() -> (LocalSender<T>, LocalReceiver<T>) {
	let shared = Rc::new(RefCell::new(LocalShared {
		queue: VecDeque::new(),
		senders: 1,
		closed: false,
		waker: None,
	}));
	(LocalSender(Rc::clone(&shared)), LocalReceiver(shared))
}

impl<T> Clone for LocalSender<T> {
	fn clone(&self) -> Self {
		self.0.borrow_mut().senders += 1;
		Self(Rc::clone(&self.0))
	}
}

impl<T> Drop for LocalSender<T> {
	fn drop(&mut self) {
		let mut st = self.0.borrow_mut();
		st.senders -= 1;
		if st.senders == 0 {
			st.closed = true;
			if let Some(w) = st.waker.take() {
				w.wake();
			}
		}
	}
}

impl<T> LocalSender<T> {
	pub fn send(&self, val: T) -> Result<(), SendError<T>> {
		let mut st = self.0.borrow_mut();
		if st.closed {
			return Err(SendError(val));
		}
		st.queue.push_back(val);
		if let Some(w) = st.waker.take() {
			w.wake();
		}
		Ok(())
	}
}

impl<T> LocalReceiver<T> {
	pub async fn recv(&mut self) -> Option<T> {
		poll_fn(|cx| {
			let mut st = self.0.borrow_mut();
			if let Some(val) = st.queue.pop_front() {
				return Poll::Ready(Some(val));
			}
			if st.closed {
				return Poll::Ready(None);
			}
			st.waker = Some(cx.waker().clone());
			Poll::Pending
		})
			.await
	}
}

impl<T> Drop for LocalReceiver<T> {
	fn drop(&mut self) {
		let mut st = self.0.borrow_mut();
		st.closed = true;
		st.queue.clear();
	}
}

#[cfg(test)]
mod tests {
	use allspark::sync::channel;
	use super::*;
	use crate::reactor::block_on;

	#[test]
	fn cross_core_mpsc_streams_and_closes() {
		let (tx, mut rx) = channel::<usize>();
		let tx2 = tx.clone();

		let t1 = std::thread::spawn(move || {
			for i in 0..50 {
				tx.send(i).unwrap();
			}
		});
		let t2 = std::thread::spawn(move || {
			for i in 50..100 {
				tx2.send(i).unwrap();
			}
		});

		let sum = block_on(async move {
			let mut total = 0;
			while let Some(v) = rx.recv().await {
				total += v;
			}
			total
		});

		t1.join().unwrap();
		t2.join().unwrap();
		assert_eq!(sum, (0..100).sum::<usize>());
	}
}
