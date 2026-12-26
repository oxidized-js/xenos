<div align="center">
<h1>Xenos</h1>
  <img src="logo.svg" alt="altera logo" />
  <h3>
A high-performance HTTP server framework for Node.js and Bun
  </h3>
</div>

Powered by the Rust `xenos` framework and
its `allspark` runtime over `napi-rs`, paired with a lightweight, zero-dependency TypeScript API.

---

## Features

- **Rust HTTP Engine:** Built on Xenos HTTP/1.1, the Allspark async runtime, and radix-tree routing via `matchit`.
- **Ergonomic TypeScript API:** Return strings, JSON objects, or custom response descriptors directly from route handlers.
- **Onion Middleware:** Supports global (`ox.use(fn)`), path-scoped (`ox.use("/api", fn)`), group-scoped, and per-route middleware.
- **Route Groups:** Organize endpoints under shared prefixes and middleware with `ox.group()`.
- **Typed Context State:** End-to-end TypeScript generics for request-scoped state (`ctx.set` / `ctx.get`).
- **Built-in Cookies:** Zero-dependency cookie parsing and `Set-Cookie` serialization (`ctx.cookie`, `ctx.setCookie`, `ctx.deleteCookie`).
- **Safe Static File Serving:** Native Rust static asset serving with automatic MIME detection and path-traversal protection.
- **Hardened Defaults:** Built-in 10 MB request body size limit, custom `notFound` hooks, and global `onError` handlers.

---

## Benchmarks

Tested locally on Apple Silicon (macOS `arm64`) using [`wrk`](https://github.com) over a 10-second run (`100%` success rate, zero dropped connections):

| Build Profile | Requests / sec | Avg Latency | p50 | p95 | p99 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Release (`--release`)** | **95,889 req/s** | 1.04 ms | 1.02 ms | 1.19 ms | 1.48 ms |
| **Debug (`dev`)** | **82,335 req/s** | 1.21 ms | 1.14 ms | 1.85 ms | 2.49 ms |

Reproduce locally:
```bash
pnpm build
pnpm bench
wrk -z 10s http://localhost:3000/
```


---

## Installation

```bash
pnpm add @oxidized-js/xenos
# or
npm install @oxidized-js/xenos
# or
bun add @oxidized-js/xenos
```

Prebuilt native binaries are automatically installed for:
- macOS (`arm64`, `x64`)
- Linux (`x64-gnu`, `arm64-gnu`)
- Windows (`x64-msvc`)

---

## Quick Start

```ts
import { XenosServer } from "@oxidized-js/xenos"

const xenos = new XenosServer()

await xenos.get("/", () => "Hello from xenos!")

await xenos.get("/users/{id}", (ctx) => {
  const id = ctx.param("id")
  const role = ctx.query("role") ?? "member"

  return { id, role }
})

await xenos.post("/echo", (ctx) => {
  const payload = ctx.json()
  return {
    status: 201,
    body: { received: payload },
  }
})

await xenos.listen(3000)
```

---

## Guide & Examples

### Responses
Route handlers and middleware can return:
- **Plain text:** `"Hello"` -> `200 text/plain charset=utf-8`
- **JSON:** `{ ok: true }` or `[1, 2, 3]` -> `200 application/json`
- **Full response object:**
  ```ts
  await xenos.get("/custom", () => ({
    status: 202,
    contentType: "application/json",
    headers: { "x-powered-by": "xenos" },
    body: { queued: true },
  }))
  ```

### Middleware
Middleware follows the async onion model (`await next()`), letting you run logic before and after downstream handlers or short-circuit early:

```ts
// Global timing middleware
xenos.use(async (ctx, next) => {
  const start = performance.now()
  const res = await next()
  const ms = (performance.now() - start).toFixed(2)
  res.headers = { ...res.headers, "x-response-time": `${ms}ms` }
  return res
})

// Path-scoped auth middleware
xenos.use("/admin", async (ctx, next) => {
  if (ctx.header("authorization") !== "Bearer secret") {
    return { status: 401, body: { error: "Unauthorized" } }
  }
  return next()
})
```

### Route Groups & Typed State
Pass a state type to `XenosServer<State>` for type-safe `ctx.set()` and `ctx.get()` across middleware and grouped routes:

```ts
type AppState = {
  userId: string
}

const xenos = new XenosServer<AppState>()

await xenos.group("/api/v1", async (v1) => {
  v1.use(async (ctx, next) => {
    ctx.set("userId", "user_123")
    return next()
  })

  await v1.get("/me", (ctx) => ({
    userId: ctx.get("userId"),
  }))
})
```

### Cookies
Read incoming cookies and attach multiple `Set-Cookie` headers cleanly:

```ts
await xenos.post("/login", (ctx) => {
  ctx.setCookie("session", "tok_xyz", {
    httpOnly: true,
    secure: true,
    sameSite: "Lax",
    path: "/",
    maxAge: 60 * 60 * 24 * 7,
  })

  return { loggedIn: true }
})

await xenos.get("/session", (ctx) => ({
  session: ctx.cookie("session") ?? null,
}))

await xenos.post("/logout", (ctx) => {
  ctx.deleteCookie("session", { path: "/" })
  return { loggedOut: true }
})
```

### Static Files
Serve static directories directly from Rust without crossing into JavaScript:

```ts
await xenos.static("/assets", "./public")
```

### Error Handling, Custom 404 & Body Limits

```ts
// Set max incoming request body size (default: 10 MB)
xenos.maxBodySize(5 * 1024 * 1024)

// Custom 404 handler (runs global middleware too)
xenos.notFound((ctx) => ({
  error: "Not Found",
  path: ctx.path,
}))

// Global error handler
xenos.onError((err, ctx) => ({
  status: 500,
  body: {
    error: err instanceof Error ? err.message : "Internal Server Error",
    path: ctx.path,
  },
}))
```

---

## API Reference

### `XenosServer<S>`

| Method | Signature | Description |
| :--- | :--- | :--- |
| `get` | `get(pattern, ...handlers)` | Register a `GET` route with optional per-route middleware. |
| `post` | `post(pattern, ...handlers)` | Register a `POST` route with optional per-route middleware. |
| `put` | `put(pattern, ...handlers)` | Register a `PUT` route with optional per-route middleware. |
| `patch` | `patch(pattern, ...handlers)` | Register a `PATCH` route with optional per-route middleware. |
| `delete` | `delete(pattern, ...handlers)` | Register a `DELETE` route with optional per-route middleware. |
| `on` | `on(method, pattern, ...handlers)` | Register a route for any HTTP method. |
| `use` | `use(fn)` / `use(prefix, fn)` | Register global or path-prefixed onion middleware. |
| `group` | `group(prefix, (router) => ...)` | Create a prefixed `RouteGroup<S>` (supports nested groups). |
| `static` | `static(urlPrefix, folderPath)` | Mount a local folder to serve static assets directly from Rust. |
| `notFound` | `notFound(handler)` | Register a custom 404 handler (executes global middleware). |
| `onError` | `onError(handler)` | Register a global error handler `(err, ctx) => response`. |
| `maxBodySize` | `maxBodySize(bytes)` | Set max request payload size in bytes (default: `10485760`). |
| `listen` | `listen(port)` | Finalize route setup and bind the HTTP server to `port`. |

### `RouteGroup<S>`

| Method | Signature | Description |
| :--- | :--- | :--- |
| `use` | `use(fn)` | Attach middleware to all routes in this group and child groups. |
| `group` | `group(prefix, (router) => ...)` | Create a nested sub-group inheriting parent prefix & middleware. |
| `get` / `post` / `put` / `patch` / `delete` / `on` | `get(pattern, ...handlers)` | Register a route prefixed with the group's path. |

### `Context<S>`

| Property / Method | Type / Signature | Description |
| :--- | :--- | :--- |
| `method` | `string` | HTTP method (e.g., `"GET"`, `"POST"`). |
| `path` | `string` | Request URL path without query string. |
| `body` | `Buffer` | Raw request payload buffer. |
| `state` | `S` | Request-scoped typed state object. |
| `set` | `set(key, value)` | Store a typed value in `ctx.state`. |
| `get` | `get(key)` | Retrieve a typed value from `ctx.state`. |
| `param` | `param(name): string \| undefined` | Get a matched route parameter (e.g., `{id}`). |
| `query` | `query(name): string \| undefined` | Get a URL query parameter value. |
| `header` | `header(name): string \| undefined` | Get a request header (case-insensitive). |
| `text` | `text(): string` | Decode `ctx.body` as a UTF-8 string. |
| `json` | `json<T>(): T` | Parse `ctx.body` as JSON. |
| `cookie` | `cookie(name): string \| undefined` | Read a parsed request cookie by name. |
| `setCookie` | `setCookie(name, value, options?)` | Append a `Set-Cookie` header to the response. |
| `deleteCookie` | `deleteCookie(name, options?)` | Expire a cookie immediately (`Max-Age=0`). |

### Types

#### `CookieOptions`
```ts
interface CookieOptions {
  path?: string
  domain?: string
  maxAge?: number
  expires?: Date
  httpOnly?: boolean
  secure?: boolean
  sameSite?: "Strict" | "Lax" | "None"
}
```

#### `FullResponse`
```ts
interface FullResponse {
  status?: number
  body?: unknown
  headers?: Record<string, string>
  contentType?: string
}
```

---

## Architecture

```text
├── crates/
│   ├── xenos/                  # Xenos/Allspark HTTP server, radix router, and static file handler
│   └── xenos_macros/           # Rocket style proc macros for route declarations
└── packages/
    └── xenos_node_addon/       # napi-rs bindings for TypeScript framework, middleware pipeline, and cookie helpers
```

---

## Local Development

```bash
# Install workspace dependencies
pnpm install

# Build native Rust addon + TypeScript library
pnpm build

# Run the playground server
pnpm playground
```

---

## License

MIT
