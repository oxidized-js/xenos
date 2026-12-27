<div align="center">
<h1>Allspark</h1>
  <img src="allspark.svg" alt="altera logo" />
  <h3>
Thread-per-core async runtime
  </h3>
</div>

## Features

- `block_on` drives a root future and polls tasks spawned with `spawn_local`.
- Convenience macros `#[allspark::main]` and `#[allspark::test]`.
- `run_worker` accepts connections from a non-blocking standard TCP listener and runs a connection future for each accepted stream.
- `TcpListener`, `UdpSocket`, and `TcpStream` provide async readiness-based networking.
- `tls` feature provides a `rustls` client stream with WebPKI root certificates.
- `sleep` and `timeout` provide timer futures driven by the reactor.
- `spawn_blocking` runs a closure on a separate OS thread.
- `oneshot` provides a one-value channel between tasks or threads.

## Benchmarks
### Debug `wrk -t8 -c256 -d10s http://127.0.0.1:8000`
````text
  8 threads and 256 connections
  Thread Stats   Avg      Stdev     Max   +/- Stdev
    Latency     2.49ms    3.02ms  81.63ms   98.89%
    Req/Sec    13.96k     1.19k   36.20k    93.12%
  1111677 requests in 10.09s, 111.32MB read
Requests/sec: 110215.57
Transfer/sec:     11.04MB
````

### Prod ` wrk -t8 -c256 -d10s http://127.0.0.1:8000`
```text
  8 threads and 256 connections
  Thread Stats   Avg      Stdev     Max   +/- Stdev
    Latency     2.38ms    3.02ms  83.89ms   98.26%
    Req/Sec    15.14k     1.31k   32.00k    94.00%
  1207155 requests in 10.02s, 120.88MB read
Requests/sec: 120429.68
Transfer/sec:     12.06MB 
```

## Installation

Add Allspark to your `Cargo.toml`:

```toml
[dependencies]
allspark = "0.1"
```

Enable TLS support when needed:

```toml
allspark = { version = "0.1", features = ["tls"] }
```

For workspace development, the crate is available at `crates/allspark`.

## Quick start

Use `#[allspark::main]` to run an async entry point on a runtime created on the current thread. Runtime-bound operations such as timers and async sockets must be used while a runtime is active:

```rust
use std::time::Duration;

#[allspark::main]
async fn main() {
    allspark::sleep(Duration::from_millis(100)).await;
    println!("timer completed");
}
```

By default, the generated synchronous `main` returns when its async body completes. Add `keep_alive` to keep the runtime running after the body returns, for example when it has spawned background tasks:

```rust
#[allspark::main(keep_alive)]
async fn main() {
    allspark::spawn_local(async {
        loop {
            allspark::sleep(std::time::Duration::from_secs(60)).await;
            println!("background task is still running");
        }
    });
}
```

For manual runtime control, `block_on` drives a future directly:

```rust
use std::time::Duration;

fn main() {
    allspark::block_on(async {
        allspark::sleep(Duration::from_millis(100)).await;
        println!("timer completed");
    });
}
```

Use `spawn_local` from within `#[allspark::main]`, `block_on`, or a `run_worker` connection future to schedule additional local tasks:

```rust
#[allspark::main]
async fn main() {
    allspark::spawn_local(async {
        allspark::sleep(std::time::Duration::from_secs(1)).await;
        println!("background task completed");
    });

    allspark::sleep(std::time::Duration::from_millis(10)).await;
}
```

Spawned local tasks do not need to be `Send`. They are driven by the same runtime worker as the future that spawned them.



## Networking

`TcpListener::bind` and `UdpSocket::bind` register sockets with the current runtime. Their async methods wait for readiness without blocking the worker:

```rust
allspark::block_on(async {
    let listener = allspark::TcpListener::bind("127.0.0.1:4000")
        .expect("bind TCP listener");

    loop {
        match listener.accept().await {
            Ok((_io, peer)) => println!("accepted connection from {peer}"),
            Err(error) => eprintln!("accept failed: {error}"),
        }
    }
});
```

`MioIo::connect` creates an outbound TCP stream. `MioIo::read` and `MioIo::write_all` are async helpers; the type also implements Hyper's `Read` and `Write` traits.

With the `tls` feature enabled, `TlsClientConfig::default()` trusts the WebPKI root set and `TlsStream::connect` performs a hostname-verified TLS client handshake over a `MioIo`.

## Timers and blocking work

`timeout(duration, future)` returns `Ok(output)` if the future completes before the deadline, or `Err(Elapsed)` if the deadline expires:

```rust
use std::time::Duration;

allspark::block_on(async {
    match allspark::timeout(Duration::from_secs(2), some_async_operation()).await {
        Ok(value) => println!("completed: {value:?}"),
        Err(_) => println!("operation timed out"),
    }
});

async fn some_async_operation() -> &'static str {
    allspark::sleep(Duration::from_millis(50)).await;
    "done"
}
```

Use `spawn_blocking` for blocking work so it runs on a separate OS thread:

```rust
let result = allspark::block_on(allspark::spawn_blocking(|| {
    std::fs::read_to_string("config.toml")
}));
```

The result of the closure is returned directly. If the worker thread panics, awaiting `spawn_blocking` panics as well.

## Runtime model

- `block_on` and `run_worker` each drive a runtime on the calling thread; they do not create a thread pool.
- `#[allspark::main]` creates and drives the same runtime as `block_on`; `keep_alive` prevents it from returning after the entry-point future completes.
- `spawn_local` accepts `'static` futures that may be `!Send`.
- Runtime-dependent APIs require an active Allspark runtime context and will panic if called outside one.
