# Xenos Roadmap

## Direction

Build Xenos as a Rust-native HTTP server whose defining ambition is **high performance at scale**. The Node/Bun bridge can remain an integration option, but it should not define the project's identity or constrain its Rust API.

Speed is a goal to validate, not a claim to make in advance. The aim is to find and improve workloads where Xenos can demonstrate a measurable advantage over established Rust frameworks such as Axum and Actix.

## Performance plan

### 1. Establish fair, repeatable comparisons

- Implement equivalent Xenos, Axum, and Actix servers for plaintext and JSON responses, then add parameterized routes and representative request handling.
- Match response bytes, routing, serialization, keep-alive behavior, release settings, and runtime configuration wherever possible.
- Run each server sequentially on the same machine with the same load generator and settings. Repeat runs on a quiet system and report the spread, not only the best result.
- Track throughput, p50/p99 latency, errors, CPU, and memory. Treat same-machine server-plus-load-generator results as local comparisons, not directly comparable TechEmpower results.
- Publish hardware, software versions, exact commands, and raw results with any benchmark claims.

### 2. Find and remove real bottlenecks

- Profile representative workloads before changing the implementation.
- Investigate routing, request parsing, response construction, serialization, and runtime scheduling separately.
- Use allocation-focused tests to find avoidable work, but keep allocator instrumentation out of timed throughput runs.
- Make one performance change at a time and retain correctness coverage and before/after benchmark results.
- Consider tradeoffs among throughput, tail latency, and resource use explicitly.

### 3. Validate claims at broader scale

- Expand the workload set toward relevant TechEmpower tests once the local comparisons are stable.
- Use a separate load-generating system or an external benchmark environment when available to reduce measurement interference and validate results under more representative conditions.
- State the exact scope and setup of each result; do not imply official or directly comparable TechEmpower scores unless measured under that benchmark's methodology.

## Product and communication

- Lead with a specific, evidenced performance strength rather than a generic “fastest” claim or API simplicity alone.
- Keep the Rust server useful on its own; present language bridges as optional integrations.
- Use benchmark findings to guide optimization priorities and sharpen Xenos's positioning.
