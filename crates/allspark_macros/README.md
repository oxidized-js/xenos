# allspark_macros

Procedural attribute macros for the [Allspark async runtime](../allspark). The macros are re-exported by `allspark` when its default `macros` feature is enabled, so most applications should depend on `allspark` rather than using this crate directly.

## Installation

```toml
[dependencies]
allspark = "0.1"
```

To disable Allspark's default features and enable only the macros:

```toml
allspark = { version = "0.1", default-features = false, features = ["macros"] }
```

## `#[allspark::main]`

Use `#[allspark::main]` on an async entry-point function. It generates a synchronous function that runs the async body with `allspark::block_on`. The function's return type and visibility are preserved.

```rust
#[allspark::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    allspark::sleep(std::time::Duration::from_millis(100)).await;
    println!("Allspark is running");
    Ok(())
}
```

The `keep_alive` option waits forever after the async body completes. This is useful when the body starts background tasks with `allspark::spawn_local` that should continue running:

```rust
#[allspark::main(keep_alive)]
async fn main() {
    allspark::spawn_local(async {
        loop {
            allspark::sleep(std::time::Duration::from_secs(60)).await;
            println!("still running");
        }
    });
}
```

`#[allspark::main]` requires an async function. The only supported option is `keep_alive`.

## `#[allspark::test]`

Use `#[allspark::test]` to run an async test on Allspark. The macro turns the test into a synchronous Rust test and executes its body with `allspark::block_on`:

```rust
#[allspark::test]
async fn timer_completes() {
    allspark::sleep(std::time::Duration::from_millis(1)).await;
}
```

It also accepts synchronous test functions, which are emitted as ordinary `#[test]` functions:

```rust
#[allspark::test]
fn ordinary_assertions_still_work() {
    assert_eq!(2 + 2, 4);
}
```

## Runtime requirements

These macros invoke the `allspark` crate by its canonical crate name. Keep `allspark` as a dependency in the crate containing the annotated function. Async functions run on Allspark's single-threaded executor; runtime-bound APIs such as timers and sockets must be used within that executor.
