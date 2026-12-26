use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

struct Shared<T> {
    value: Option<T>,
    closed: bool,
    waker: Option<Waker>,
}

pub struct Sender<T>(Arc<Mutex<Shared<T>>>);

pub struct Receiver<T>(Arc<Mutex<Shared<T>>>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecvError;

/// Provides a one-value channel between tasks or threads.
pub fn oneshot<T>() -> (Sender<T>, Receiver<T>) {
    let shared = Arc::new(Mutex::new(Shared {
        value: None,
        closed: false,
        waker: None,
    }));

    (Sender(Arc::clone(&shared)), Receiver(shared))
}

impl<T> Sender<T> {
    pub fn send(self, val: T) -> Result<(), T> {
        let mut guard = self
            .0
            .lock()
            .unwrap();
        if guard.closed {
            return Err(val);
        }

        guard.value = Some(val);

        if let Some(handle) = guard
            .waker
            .take()
        {
            handle.wake();
        }

        Ok(())
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let mut guard = self
            .0
            .lock()
            .unwrap();

        guard.closed = true;

        if let Some(handle) = guard
            .waker
            .take()
        {
            handle.wake();
        }
    }
}

impl<T> Future for Receiver<T> {
    type Output = Result<T, RecvError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self
            .0
            .lock()
            .unwrap();

        if let Some(val) = guard
            .value
            .take()
        {
            return Poll::Ready(Ok(val));
        }

        if guard.closed {
            return Poll::Ready(Err(RecvError));
        }

        guard.waker = Some(
            cx.waker()
                .clone(),
        );

        Poll::Pending
    }
}
