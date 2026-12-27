# xenos_macros

Procedural macros for the [`xenos`](https://crates.io/crates/xenos) HTTP server framework. Do not depend on this crate directly


## Features

- HTTP route attributes: `get`, `post`, `put`, `patch`, and `delete`
- Automatic route registration through `inventory`
- Handler argument extraction for JSON bodies, path parameters, query parameters, and managed state
- `ApiError` derive for structured JSON error responses

## Installation

The route macros are always available with `xenos`:

```toml
[dependencies]
xenos = "0.1"
```

To enable only API error derivation:

```toml
xenos = { version = "0.1", default-features = false, features = ["api-error"] }
```

## Route macros

Use an HTTP attribute to register an async route handler:

```rust
use serde::{Deserialize, Serialize};
use xenos::{get, post, Json, JsonBody, PathParam};

#[derive(Serialize, Deserialize)]
struct User {
    id: u64,
    name: String,
}

#[get("/users/{id}")]
async fn get_user(PathParam(id): PathParam<u64>) -> Json<User> {
    Json(User {
        id,
        name: "user1".to_owned(),
    })
}

#[post("/users")]
async fn create_user(JsonBody(user): JsonBody<User>) -> Json<User> {
    Json(user)
}
```

Register the generated routes before listening:

```rust
#[tokio::main]
async fn main() -> xenos::Result<()> {
    let server = xenos::XenosServer::new();
    server.register_routes().await?;
    server.listen(8000).await
}
```

Available route attributes:

| Macro | HTTP method |
| --- | --- |
| `#[get(pattern, Option<[middleware)>]` | `GET` |
| `#[post(pattern, Option<[middleware)>)]` | `POST` |
| `#[put(pattern, Option<[middleware)>)]` | `PUT` |
| `#[patch(pattern, Option<[middleware)>)]` | `PATCH` |
| `#[delete(pattern, Option<[middleware)>)]` | `DELETE` |

### Handler extractors

Route handlers support the extractors exported by `xenos`:

- `PathParam<T>` extracts a typed value from a route segment such as `{id}`.
- `JsonBody<T>` deserializes the JSON request body.
- `QueryParams<T>` deserializes URL query parameters.
- `State<T>` retrieves server-managed state registered with `XenosServer::manage`.

```rust
use xenos::{get, Json, PathParam, QueryParams, State};
use serde::Deserialize;

struct Config {
    app_name: String,
}

#[derive(Deserialize)]
struct Filters {
    page: Option<u64>,
}

#[get("/items/{id}")]
async fn item(
    State(config): State<Config>,
    PathParam(id): PathParam<u64>,
    QueryParams(filters): QueryParams<Filters>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "app": config.app_name,
        "id": id,
        "page": filters.page
    }))
}
```

The number of `PathParam<T>` arguments must match the number of `{...}` parameters in the route pattern. The `{{...}}` form is treated as escaped text rather than a route parameter.

Handler functions cannot accept `self`.

## API error derive

`ApiError` converts an enum into `xenos::IntoXResponse` so it can be returned from a handler as `Result<T, E>`.

```rust
use thiserror::Error;
use xenos::ApiError;

#[derive(Debug, Error, ApiError)]
enum AppError {
    #[error("User {0} not found")]
    #[api(status = 404, code = "USER_NOT_FOUND")]
    NotFound(u64),

    #[error("The resource conflicts with existing state")]
    #[api(status = 409, code = "CONFLICT", msg = "custom conflict")]
    Conflict,
}
```

For example, `AppError::Conflict` produces:

```json
{
  "error": {
    "code": "CONFLICT",
    "message": "custom conflict"
  }
}
```

Each enum variant requires:

- `status`: an HTTP status code
- `code`: an application-specific error code
- `msg`: an optional static message

Without `msg`, the macro uses `Display::to_string()` as the response message.

## Supported return types

Route handlers can return any type implementing `xenos::IntoXResponse`, including:

- `xenos::XResponse`
- `xenos::Json<T>`
- `Result<T, E>` when both `T` and `E` implement `IntoXResponse`
- Enums derived with `ApiError`

## License

MIT
