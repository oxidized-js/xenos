# xenos

`xenos` is a Rust HTTP server built on Hyper and Tokio. It provides method-based routing, request extractors, JSON helpers, managed application state, and optional attribute macros for route registration.

## Installation

```toml
[dependencies]
xenos = "0.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

Route macros are enabled by default. To use the direct method-builder API without default features:

```toml
xenos = { version = "0.1", default-features = false, features = ["http-methods"] }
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

#[tokio::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();
    server.register_routes().await?;
    server.listen(8000).await?;

    // `listen` starts the server workers and returns after startup.
    std::future::pending::<()>().await;
    Ok(())
}
```

The route attributes are `get`, `post`, `put`, `patch`, and `delete`. Route patterns use `{name}` for path parameters. The number of `PathParam<T>` handler arguments must match the number of path parameters in the pattern.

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
| `route-macros` | Enables route attributes and `register_routes()`. This is included in the default feature set. |
| `api-error` | Enables the `ApiError` derive macro for mapping enum variants to structured JSON error responses. Included by `route-macros`. |
| `http-methods` | Adds `get`, `post`, `put`, `patch`, and `delete` builder methods to `XenosServer`. |

Use the builder API by enabling `http-methods`:

```rust
use xenos::{XResponse, XenosServer};

#[tokio::main]
async fn main() -> xenos::Result<()> {
    let server = XenosServer::new();
    server
        .get("/", |_request| async { XResponse::text("Hello, world!") })
        .await?;
    server.listen(8000).await?;
    std::future::pending::<()>().await;
    Ok(())
}
```

The builder methods do not require route macros or `register_routes()`. The lower-level `route(method, pattern, handler)` and `on(method, pattern, handler)` methods are also available.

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
- `serve_static(url_prefix, directory).await` mounts a directory for static files. Files are cached on first request; changes to cached files are picked up after restarting the server.
- `XENOS_WORKERS` sets the number of server workers. By default, Xenos uses the available parallelism reported by the system.

## License

MIT
