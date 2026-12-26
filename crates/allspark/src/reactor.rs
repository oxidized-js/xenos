use std::cell::{RefCell, UnsafeCell};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Waker};
use std::time::Instant;

use mio::net::TcpListener;
use mio::{Events, Interest, Poll, Registry, Token, Waker as MioWaker};

use crate::io::MioIo;
use crate::slab::TaskSlab;
use crate::timer::TimerEntry;
use crate::waker::{create_local_waker, pop_ready, push_ready};

pub(crate) const WAKER_TOKEN: Token = Token(usize::MAX);

type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;

struct Task {
    future: UnsafeCell<LocalFuture>,
    waker: Waker,
}

pub(crate) struct CoreContext {
    pub(crate) registry: Rc<Registry>,
    tasks: RefCell<TaskSlab<Task>>,
    pub(crate) io_wakers: RefCell<TaskSlab<Option<Waker>>>,
    pub(crate) timers: RefCell<BinaryHeap<Reverse<TimerEntry>>>,
    pub(crate) remote_ready: Arc<Mutex<VecDeque<usize>>>,
    pub(crate) mio_waker: Arc<MioWaker>,
}

impl CoreContext {
    #[inline]
    pub(crate) fn alloc_io_token(&self) -> Token {
        Token(
            self.io_wakers
                .borrow_mut()
                .insert(None),
        )
    }

    #[inline]
    pub(crate) fn register_io_waker(&self, token: Token, waker: &Waker) {
        if let Some(slot) = self
            .io_wakers
            .borrow_mut()
            .get_mut(token.0)
        {
            *slot = Some(waker.clone());
        }
    }

    #[inline]
    pub(crate) fn free_io_token(&self, token: Token) {
        self.io_wakers
            .borrow_mut()
            .remove(token.0);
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
        let core = cell
            .borrow()
            .as_ref()
            .expect("called outside allspark worker/block_on")
            .clone();

        f(&core)
    })
}

pub fn spawn_local<F>(fut: F)
where
    F: Future<Output = ()> + 'static,
{
    with_core(|core| {
        let mut tasks = core
            .tasks
            .borrow_mut();
        let idx = tasks.next_key();
        let waker = create_local_waker(idx);

        tasks.insert(Task {
            future: UnsafeCell::new(Box::pin(fut)),
            waker,
        });

        push_ready(idx);
    });
}

#[inline]
fn drain_ready_tasks(core: &Rc<CoreContext>, root_idx: Option<usize>) -> bool {
    let mut root_woken = false;

    if let Ok(mut remote) = core
        .remote_ready
        .try_lock()
    {
        while let Some(idx) = remote.pop_front() {
            push_ready(idx);
        }
    }

    while let Some(idx) = pop_ready() {
        if Some(idx) == root_idx {
            root_woken = true;
            continue;
        }

        let task = core
            .tasks
            .borrow_mut()
            .get_mut(idx)
            .map(|task| {
                (
                    task.future
                        .get(),
                    task.waker
                        .clone(),
                )
            });

        if let Some((ptr, waker)) = task {
            let mut cx = Context::from_waker(&waker);

            // Safety:
            let is_ready = unsafe {
                (*ptr)
                    .as_mut()
                    .poll(&mut cx)
                    .is_ready()
            };

            if is_ready {
                core.tasks
                    .borrow_mut()
                    .remove(idx);
            }
        }
    }
    root_woken
}

fn drive_once(
    poll: &mut Poll,
    events: &mut Events,
    core: &Rc<CoreContext>,
    root_idx: Option<usize>,
) -> io::Result<()> {
    // Drain ready tasks; if `root_fut` was woken (e.g. by `oneshot`), return immediately to poll it!
    if drain_ready_tasks(core, root_idx) {
        return Ok(());
    }

    let timeout = core
        .timers
        .borrow()
        .peek()
        .map(|Reverse(entry)| {
            entry
                .deadline
                .saturating_duration_since(Instant::now())
        });

    poll.poll(events, timeout)?;

    if !core
        .timers
        .borrow()
        .is_empty()
    {
        let now = Instant::now();

        let mut timers = core
            .timers
            .borrow_mut();

        while let Some(Reverse(top)) = timers.peek() {
            if top.deadline <= now {
                top.waker
                    .wake_by_ref();

                timers.pop();
            }
            else {
                break;
            }
        }
    }

    {
        let mut wakers = core
            .io_wakers
            .borrow_mut();

        for event in events.iter() {
            let token = event.token();

            if token == WAKER_TOKEN {
                continue;
            }

            if let Some(Some(waker)) = wakers
                .get_mut(token.0)
                .map(Option::take)
            {
                waker.wake();
            }
        }
    }

    let _ = drain_ready_tasks(core, root_idx);

    Ok(())
}

pub fn block_on<F: Future>(fut: F) -> F::Output {
    let mut poll = Poll::new().expect("failed to create mio Poll");

    let registry = Rc::new(
        poll.registry()
            .try_clone()
            .expect("failed to clone registry"),
    );

    let mio_waker = MioWaker::new(poll.registry(), WAKER_TOKEN).expect("failed to create MioWaker");

    let core = Rc::new(CoreContext {
        registry,
        tasks: RefCell::new(TaskSlab::with_capacity(4096)),
        io_wakers: RefCell::new(TaskSlab::with_capacity(4096)),
        timers: RefCell::new(BinaryHeap::new()),
        remote_ready: Arc::new(Mutex::new(VecDeque::with_capacity(64))),
        mio_waker: Arc::from(mio_waker),
    });

    CURRENT_CORE.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&core)));

    let mut root_fut = Box::pin(fut);

    let mut events = Events::with_capacity(4096);

    let root_idx = usize::MAX - 1;

    let root_waker = create_local_waker(root_idx);

    loop {
        let mut cx = Context::from_waker(&root_waker);

        if let std::task::Poll::Ready(out) = root_fut
            .as_mut()
            .poll(&mut cx)
        {
            CURRENT_CORE.with(|cell| *cell.borrow_mut() = None);

            return out;
        }

        drive_once(&mut poll, &mut events, &core, Some(root_idx)).expect("reactor poll failed");
    }
}

pub fn run_worker<F, Fut>(std_listener: std::net::TcpListener, make_conn_fut: F) -> io::Result<()>
where
    F: Fn(MioIo) -> Fut,
    Fut: Future<Output = ()> + 'static,
{
    block_on(async move {
        let listener_token = with_core(|c| c.alloc_io_token());

        let mut listener = TcpListener::from_std(std_listener);

        with_core(|c| {
            c.registry
                .register(&mut listener, listener_token, Interest::READABLE)
        })?;

        loop {
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nodelay(true);

                        if let Ok(io) = MioIo::from_mio(stream) {
                            spawn_local(make_conn_fut(io));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e),
                }
            }

            let mut yielded = false;

            std::future::poll_fn(|cx| {
                if yielded {
                    std::task::Poll::Ready(())
                }
                else {
                    yielded = true;

                    with_core(|c| c.register_io_waker(listener_token, cx.waker()));

                    std::task::Poll::Pending
                }
            })
            .await;
        }
    })
}



#[cfg(test)]
mod tests {

    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    };
    use std::task::Poll;
    use std::time::Duration;

    use super::*;
    use crate::{sleep, timeout};

    struct WaitForExternalWake {
        waker_tx: Option<mpsc::Sender<Waker>>,
        completed: Arc<AtomicBool>,
    }

    impl Future for WaitForExternalWake {
        type Output = ();

        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            let this = self.get_mut();

            if let Some(tx) = this
                .waker_tx
                .take()
            {
                tx.send(
                    cx.waker()
                        .clone(),
                )
                .expect("test thread receives the task waker");

                Poll::Pending
            }
            else {
                this.completed
                    .store(true, Ordering::Release);

                Poll::Ready(())
            }
        }
    }

    #[test]

    fn wakes_spawned_tasks_from_another_thread() {
        let (waker_tx, waker_rx) = mpsc::channel::<Waker>();

        let completed = Arc::new(AtomicBool::new(false));

        let wake_thread = std::thread::spawn(move || {
            waker_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("spawned task registers its waker")
                .wake();
        });

        block_on(async {
            spawn_local(WaitForExternalWake {
                waker_tx: Some(waker_tx),
                completed: Arc::clone(&completed),
            });

            timeout(Duration::from_secs(2), async {
                while !completed.load(Ordering::Acquire) {
                    sleep(Duration::from_millis(1)).await;
                }
            })
            .await
            .expect("remote wake re-schedules the task");
        });

        wake_thread
            .join()
            .expect("wake thread completes");
    }
}
