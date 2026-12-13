use crate::io::MioIo;
use crate::slab::TaskSlab;
use crate::timer::TimerEntry;
use crate::waker::{create_waker, WakeState};
use mio::net::TcpListener;
use mio::{Events, Interest, Poll, Registry, Token, Waker as MioWaker};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Waker};
use std::time::Instant;

pub(crate) const WAKER_TOKEN: Token = Token(usize::MAX);
type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;

pub(crate) struct CoreContext {
	pub(crate) registry: Rc<Registry>,
	pub(crate) wake_state: Arc<WakeState>,
	pub(crate) tasks: RefCell<TaskSlab<LocalFuture>>,
	pub(crate) io_wakers: RefCell<TaskSlab<Option<Waker>>>,
	pub(crate) timers: RefCell<BinaryHeap<Reverse<TimerEntry>>>,
}

impl CoreContext {
	pub(crate) fn alloc_io_token(&self) -> Token {
		let idx = self.io_wakers.borrow_mut().insert(None);
		Token(idx)
	}

	pub(crate) fn register_io_waker(&self, token: Token, waker: &Waker) {
		if let Some(slot) = self.io_wakers.borrow_mut().get_mut(token.0) {
			*slot = Some(waker.clone());
		}
	}

	pub(crate) fn free_io_token(&self, token: Token) {
		self.io_wakers.borrow_mut().remove(token.0);
	}
}

thread_local! {
    pub(crate) static CURRENT_CORE: RefCell<Option<Rc<CoreContext>>> = const { RefCell::new(None) };
}

pub(crate) fn with_core<F, R>(f: F) -> R
where
	F: FnOnce(&Rc<CoreContext>) -> R,
{
	CURRENT_CORE.with(|cell| {
		let core = cell
			.borrow()
			.as_ref()
			.expect("called outside runtime worker/block_on")
			.clone();
		f(&core)
	})
}

pub fn spawn_local<F>(fut: F)
where
	F: Future<Output = ()> + 'static,
{
	with_core(|core| {
		let idx = core.tasks.borrow_mut().insert(Box::pin(fut));
		core.wake_state.ready_queue.lock().unwrap().push_back(idx);
	});
}

fn drive_once(
	poll: &mut Poll,
	events: &mut Events,
	core: &Rc<CoreContext>,
	skip_task_idx: Option<usize>,
) -> io::Result<()> {
	// 1. Poll ready local tasks
	loop {
		let next_idx = core.wake_state.ready_queue.lock().unwrap().pop_front();
		let Some(idx) = next_idx else { break };
		if Some(idx) == skip_task_idx {
			continue;
		}

		let mut fut_opt = core
			.tasks
			.borrow_mut()
			.get_mut(idx)
			.map(|f| std::mem::replace(f, Box::pin(std::future::pending())));

		if let Some(mut fut) = fut_opt.take() {
			let waker = create_waker(idx, Arc::clone(&core.wake_state));
			let mut cx = Context::from_waker(&waker);
			if fut.as_mut().poll(&mut cx).is_ready() {
				core.tasks.borrow_mut().remove(idx);
			} else if let Some(slot) = core.tasks.borrow_mut().get_mut(idx) {
				*slot = fut;
			}
		}
	}

	// 2. Wait for OS readiness events up to next timer deadline
	let timeout = core
		.timers
		.borrow()
		.peek()
		.map(|Reverse(entry)| entry.deadline.saturating_duration_since(Instant::now()));

	poll.poll(events, timeout)?;

	// 3. Fire expired timers
	let now = Instant::now();
	{
		let mut timers = core.timers.borrow_mut();
		let mut rq = core.wake_state.ready_queue.lock().unwrap();
		while let Some(Reverse(top)) = timers.peek() {
			if top.deadline <= now {
				rq.push_back(top.task_idx);
				timers.pop();
			} else {
				break;
			}
		}
	}

	// 4. Wake tasks waiting on ready I/O tokens
	for event in events.iter() {
		let token = event.token();
		if token == WAKER_TOKEN {
			continue;
		}
		if let Some(Some(waker)) = core.io_wakers.borrow_mut().get_mut(token.0).map(Option::take) {
			waker.wake();
		}
	}

	Ok(())
}

pub fn block_on<F: Future>(fut: F) -> F::Output {
	let mut poll = Poll::new().expect("failed to create mio Poll");
	let registry = Rc::new(poll.registry().try_clone().expect("failed to clone registry"));
	let mio_waker = MioWaker::new(poll.registry(), WAKER_TOKEN).expect("failed to create MioWaker");

	let wake_state = Arc::new(WakeState {
		ready_queue: Mutex::new(VecDeque::with_capacity(64)),
		mio_waker,
	});

	let core = Rc::new(CoreContext {
		registry,
		wake_state: Arc::clone(&wake_state),
		tasks: RefCell::new(TaskSlab::with_capacity(64)),
		io_wakers: RefCell::new(TaskSlab::with_capacity(64)),
		timers: RefCell::new(BinaryHeap::new()),
	});

	CURRENT_CORE.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&core)));

	let mut root_fut = Box::pin(fut);
	let mut events = Events::with_capacity(64);
	let root_idx = usize::MAX - 1;

	loop {
		let root_waker = create_waker(root_idx, Arc::clone(&wake_state));
		let mut cx = Context::from_waker(&root_waker);
		if let std::task::Poll::Ready(out) = root_fut.as_mut().poll(&mut cx) {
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
			let stream = std::future::poll_fn(|cx| match listener.accept() {
				Ok((stream, _)) => std::task::Poll::Ready(Ok(stream)),
				Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
					with_core(|c| c.register_io_waker(listener_token, cx.waker()));
					std::task::Poll::Pending
				}
				Err(e) => std::task::Poll::Ready(Err(e)),
			})
				.await?;

			let _ = stream.set_nodelay(true);
			if let Ok(io) = MioIo::from_mio(stream) {
				spawn_local(make_conn_fut(io));
			}
		}
	})
}
