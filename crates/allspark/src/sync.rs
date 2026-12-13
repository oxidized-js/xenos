use crate::reactor::with_core;
use crate::waker::RemoteWakeHandle;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

struct Shared<T> {
    value: Option<T>,
    closed: bool,
    waker: Option<RemoteWakeHandle>,
}

pub struct Sender<T>(Arc<Mutex<Shared<T>>>);
pub struct Receiver<T>(Arc<Mutex<Shared<T>>>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecvError;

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

        let task_idx = cx
            .waker()
            .data() as usize;
        let handle = with_core(|c| RemoteWakeHandle {
            task_idx,
            remote_ready: Arc::clone(&c.remote_ready),
            mio_waker: Arc::clone(&c.mio_waker),
        });
        guard.waker = Some(handle);
        Poll::Pending
    }
}
