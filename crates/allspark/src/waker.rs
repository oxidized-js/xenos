use mio::Waker as MioWaker;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::task::{RawWaker, RawWakerVTable, Waker};

pub(crate) struct WakeState {
    pub(crate) ready_queue: Mutex<VecDeque<usize>>,
    pub(crate) mio_waker: MioWaker,
}

pub(crate) struct TaskWakerData {
    pub(crate) task_idx: usize,
    pub(crate) wake_state: Arc<WakeState>,
}

pub(crate) fn create_waker(task_idx: usize, wake_state: Arc<WakeState>) -> Waker {
    let data = Box::into_raw(Box::new(TaskWakerData { task_idx, wake_state })) as *const ();
    unsafe { Waker::from_raw(RawWaker::new(data, &VTABLE)) }
}

/// `RawWakerVTable` is Rust's lowest-level manual virtual method table (C-style function pointers) for `std::task::Waker`.
/// Because `std::task::Waker` has to work across every runtime on earth (embedded microcontrollers without Box, tokio, mio, OS threads)
/// without knowing what type backs it, Rust builds it out of a raw *const () data pointer plus 4 function pointers:
///
/// 1. `clone(ptr)`: Called when someone clones the Waker (e.g., passing it to a timer or another thread).
/// It allocates a copy of TaskWakerData and returns a new RawWaker.
///
/// 2. `wake(ptr)`: Called when `waker.wake()` consumes the Waker by value.
/// It pushes task_idx onto ready_queue, rings mio_waker.wake() to unblock poll.poll(), and frees TaskWakerData.
///
/// 3. `wake_by_ref(ptr)`: Called when `waker.wake_by_ref()` wakes the task without consuming the Waker.
/// It pushes task_idx and rings `mio_waker.wake()`, leaving `TaskWakerData` alive.
///
/// 4. `drop(ptr)`: Called when a Waker goes out of scope without being woken.
/// It frees the `Box<TaskWakerData>` so nothing leaks.
static VTABLE: RawWakerVTable = RawWakerVTable::new(
    |ptr| {
        let data = unsafe { &*(ptr as *const TaskWakerData) };
        let cloned = Box::into_raw(Box::new(TaskWakerData {
            task_idx: data.task_idx,
            wake_state: Arc::clone(&data.wake_state),
        })) as *const ();
        RawWaker::new(cloned, &VTABLE)
    },
    |ptr| {
        let data = unsafe { Box::from_raw(ptr as *mut TaskWakerData) };
        data.wake_state.ready_queue.lock().unwrap().push_back(data.task_idx);
        let _ = data.wake_state.mio_waker.wake();
    },
    |ptr| {
        let data = unsafe { &*(ptr as *const TaskWakerData) };
        data.wake_state.ready_queue.lock().unwrap().push_back(data.task_idx);
        let _ = data.wake_state.mio_waker.wake();
    },
    |ptr| unsafe { drop(Box::from_raw(ptr as *mut TaskWakerData)) },
);
