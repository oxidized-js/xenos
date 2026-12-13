use crate::reactor::CURRENT_CORE;
use std::cmp::{Ordering, Reverse};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

pub(crate) struct TimerEntry {
    pub(crate) deadline: Instant,
    pub(crate) task_idx: usize,
}

impl PartialEq for TimerEntry {
    fn eq(&self, other: &Self) -> bool {
        self.deadline == other.deadline && self.task_idx == other.task_idx
    }
}
impl Eq for TimerEntry {}
impl PartialOrd for TimerEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for TimerEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.deadline
            .cmp(&other.deadline)
    }
}

/// Non-blocking async sleep driven directly by `mio::Poll` timeout (`kevent`/`epoll_wait`).
pub fn sleep(duration: Duration) -> Sleep {
    Sleep {
        deadline: Instant::now() + duration,
        registered: false,
    }
}

pub struct Sleep {
    deadline: Instant,
    registered: bool,
}

impl Future for Sleep {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if Instant::now() >= self.deadline {
            return Poll::Ready(());
        }
        if !self.registered {
            self.registered = true;
            let task_idx = cx
                .waker()
                .data() as usize;
            CURRENT_CORE.with(|cell| {
                if let Some(core) = cell
                    .borrow()
                    .as_ref()
                {
                    core.timers
                        .borrow_mut()
                        .push(Reverse(TimerEntry {
                            deadline: self.deadline,
                            task_idx,
                        }));
                }
            });
        }
        Poll::Pending
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elapsed;

impl std::fmt::Display for Elapsed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "deadline has elapsed")
    }
}

impl std::error::Error for Elapsed {}

pub async fn timeout<F: Future>(duration: Duration, fut: F) -> Result<F::Output, Elapsed> {
    let mut fut = std::pin::pin!(fut);
    let mut timer = std::pin::pin!(sleep(duration));

    std::future::poll_fn(|cx| {
        if let Poll::Ready(val) = fut
            .as_mut()
            .poll(cx)
        {
            return Poll::Ready(Ok(val));
        }
        if timer
            .as_mut()
            .poll(cx)
            .is_ready()
        {
            return Poll::Ready(Err(Elapsed));
        }
        Poll::Pending
    })
    .await
}
