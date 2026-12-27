<div align="center">
<h1>Xenos</h1>
  <img src="xenos.svg" alt="altera logo" />
  <h3>
High performance ergonomic HTTP framework
  </h3>
</div>

## Features
- **Thread-per-core architecture:** `allspark` based event loops per worker thread with pipelined HTTP/1.1 response batching.
- **Attribute macros & method routing:** Define routes with `#[get]`, `#[post]`, `#[put]`, `#[patch]`, and `#[delete]` or register closures directly via `server.get(...)`.
- **Zero-copy extractors & SIMD JSON:** Typed `PathParam<T>`, `QueryParams<T>`, `State<T>`, and `sonic-rs`-powered `Json<T>` / `JsonBody<T>`.
- **Composable middleware & typed errors:** Attach per-route middleware (`middleware = [auth]`) and derive HTTP error responses with `#[derive(ApiError)]`.
- **Optional TLS (`tls` feature)**: Built-in `rustls` support.
- **Static file serving**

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
```

## Installation

```toml
[dependencies]
xenos = "0.1"
```

## Quick start

Define async handlers with route attributes, then register the collected routes before starting the server:

```rust
use serde::Serialize;
use xenos::{get, Json, PathParam, XenosServer};

#[derive(Serialize)]
struct User {
    id: u64,
    name: &'static str,
}

#[get("/users/{id}")]
async fn get_user(PathParam(id): PathParam<u64>) -> Json<User> {
    Json(User { id, name: "Ada" })
}

#[xenos::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();
    server.register_routes().await?;
    server.listen(8000).await?;

    Ok(())
}
```

The route attributes are `get`, `post`, `put`, `patch`, and `delete`. Route patterns use `{name}` for path parameters. The number of `PathParam<T>` handler arguments must match the number of path parameters in the pattern.

## TLS

Enable the `tls` feature and pass a configured `rustls::ServerConfig` to `listen_tls`:

```toml
xenos = { version = "0.1", features = ["tls"] }
rustls = "0.23"
```

`listen_tls(port, config)` serves HTTPS using the certificate and key in that config. Xenos currently serves HTTP/1.1 only and advertises only the `http/1.1` ALPN protocol.

## Request extractors and responses

Route macro handlers can use these extractors:

- `PathParam<T>` parses a matched path segment into `T`.
- `QueryParams<T>` deserializes query parameters into a Serde type.
- `JsonBody<T>` reads and deserializes a JSON request body.
- `State<T>` retrieves application state previously added with `server.manage(value).await`.

Handlers can return `XResponse`, `Json<T>`, or `Result<T, E>` when both result types implement `IntoXResponse`.

```rust
use serde::Deserialize;
use xenos::{get, QueryParams, State, Json};

struct AppConfig {
    app_name: String,
}

#[derive(Deserialize)]
struct Search {
    q: String,
}

#[get("/search")]
async fn search(
    State(config): State<AppConfig>,
    QueryParams(query): QueryParams<Search>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "app": config.app_name,
        "query": query.q
    }))
}
```

For manual request handling, `XenosServer::on` accepts an async closure receiving `XRequest`. The request exposes its method, path, headers, path and query parameters, and body-reading helpers. Responses can be built with `XResponse::text`, `XResponse::json`, or `XResponse::html`, then customized with `.status(...)`.

## Features

| Feature | Description |
| --- | --- |
| `open-api` | OpenAPI integration via `Utopia`. |
| `tls` | Adds rustls support for HTTPS with the built-in HTTP/1.1 server. |
| `tower` | Enables generic `Tower` middleware and middleware layers compatible with Hyper services. |

### Tower and Hyper middleware

Enable the `tower` feature to use `xenos::middleware`:

```toml
xenos = { version = "0.1", features = ["tower"] }
```

`MiddlewareLayer` wraps a generic Tower `Service`; `HyperMiddlewareLayer` wraps a Hyper `Service`. Each middleware receives the request and a `Next` handle. Call `next.run(request).await` to continue to the inner service, or return a response directly to short-circuit. The generic Tower layer delegates readiness checks and requires the wrapped service to be `Clone`.

```rust,ignore
use hyper::{body::Incoming, header::{HeaderName, HeaderValue}, Request};
use xenos::middleware::{HyperMiddlewareLayer, HyperNext};

let layer = HyperMiddlewareLayer::new(
    |request: Request<Incoming>, next: HyperNext<AppService>| async move {
        let mut response = next.run(request).await?;
        response.headers_mut().insert(
            HeaderName::from_static("x-powered-by"),
            HeaderValue::from_static("xenos"),
        );
        Ok(response)
    },
);
let service = layer.layer(app_service);
```

To derive API errors, annotate each enum variant with an HTTP status and application error code. An optional `msg` overrides the message generated from the error's `Display` implementation:

```rust
use xenos::ApiError;

#[derive(ApiError)]
enum AppError {
    #[api(status = 404, code = "NOT_FOUND", msg = "Not found")]
    NotFound,
    #[api(status = 409, code = "CONFLICT", msg = "Already exists")]
    Conflict,
}
```

## Server configuration

- `manage(value).await` registers a `Send + Sync + 'static` value retrievable through `State<T>`.
- `set_max_body_size(bytes).await` changes the request body limit.
- `set_not_found(handler).await` installs a custom not-found handler.
- `serve_static(url_prefix, directory).await` mounts a directory for static files. Directories serve `index.html` when present, otherwise a browsable directory listing. Files are cached on first request; changes to cached files are picked up after restarting the server.
- `XENOS_WORKERS` sets the number of server workers. By default, Xenos uses the available parallelism reported by the system.

## License

MIT
