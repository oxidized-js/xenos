use crate::sync::oneshot;

/// Runs a blocking CPU or disk I/O closure on an OS thread and awaits its result asynchronously.
pub async fn spawn_blocking<F, R>(f: F) -> R
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    let (tx, rx) = oneshot();

    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.await
        .expect("spawn_blocking worker panicked")
}
