# allspark_macros

Procedural attribute macros for the [Allspark async runtime](../allspark). Do not depend directly on this crate

## Runtime requirements

These macros invoke the `allspark` crate by its canonical crate name. Keep `allspark` as a dependency in the crate containing the annotated function. Async functions run on Allspark's single-threaded executor; runtime-bound APIs such as timers and sockets must be used within that executor.
