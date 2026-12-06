import { describe, expect, test } from "bun:test"
import { createServer, createConnection } from "node:net"
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { OxideServer } from "../ts/index.ts"
import type { Middleware } from "../ts/types.ts"

// Keep the number of native worker threads small so the suite stays quick.
process.env.OXIDE_WORKERS = "1"

type Started = {
	ox: OxideServer<any>
	port: number
	base: string
}

function getFreePort(): Promise<number> {
	return new Promise((resolve, reject) => {
		const server = createServer()
		server.once("error", reject)
		server.listen(0, "127.0.0.1", () => {
			const address = server.address()
			if( !address || typeof address === "string" ) {
				server.close()
				reject(new Error("could not determine a free port"))
				return
			}

			const port = address.port
			server.close(() => resolve(port))
		})
	})
}

async function waitForPort(port: number): Promise<void> {
	const deadline = Date.now() + 5_000

	for( ; ; ) {
		const connected = await new Promise<boolean>((resolve) => {
			const socket = createConnection({ host: "127.0.0.1", port })
			socket.once("connect", () => {
				socket.destroy()
				resolve(true)
			})
			socket.once("error", () => {
				socket.destroy()
				resolve(false)
			})
		})

		if( connected ) {
			return
		}
		if( Date.now() >= deadline ) {
			throw new Error(`server did not start listening on port ${ port }`)
		}

		await new Promise((resolve) => setTimeout(resolve, 10))
	}
}

async function startServer<S extends Record<string, any> = Record<string, any>>(
	configure: (ox: OxideServer<S>) => void | Promise<void>,
): Promise<Started> {
	const ox = new OxideServer<S>()
	await configure(ox)

	const port = await getFreePort()
	await ox.listen(port)
	await waitForPort(port)

	return {
		ox,
		port,
		base: `http://127.0.0.1:${ port }`,
	}
}

describe("OxideServer integration", () => {
	test("dispatches every registered HTTP method", async () => {
		const { base } = await startServer(async (ox) => {
			await ox.get("/method", (ctx) => ctx.method)
			await ox.post("/method", (ctx) => ctx.method)
			await ox.put("/method", (ctx) => ctx.method)
			await ox.patch("/method", (ctx) => ctx.method)
			await ox.delete("/method", (ctx) => ctx.method)
			await ox.on("OPTIONS", "/method", (ctx) => ctx.method)
		})

		for( const method of [ "GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS" ] ) {
			const response = await fetch(`${ base }/method`, { method })
			expect(response.status).toBe(200)
			expect(await response.text()).toBe(method)
		}

		const response = await fetch(`${ base }/method`, { method: "TRACE" })
		expect(response.status).toBe(404)
	})

	test("runs global, prefix, and route middleware in registration order", async () => {
		const routeMiddleware: Middleware<{ trace: string[] }> = async (ctx, next) => {
			ctx.get("trace").push("route")
			return next()
		}

		const { base } = await startServer<{ trace: string[] }>(async (ox) => {
			ox.use(async (ctx, next) => {
				ctx.set("trace", [ "global-1" ])
				return next()
			})
			ox.use("/api", async (ctx, next) => {
				ctx.get("trace").push("api")
				return next()
			})
			ox.use(async (ctx, next) => {
				ctx.get("trace").push("global-2")
				return next()
			})

			const handler = (ctx: any) => ({
				path: ctx.path,
				trace: ctx.get("trace"),
			})

			await ox.get("/api", routeMiddleware, handler)
			await ox.get("/api/users", routeMiddleware, handler)
			await ox.get("/apix", routeMiddleware, handler)
		})

		const exact = await (await fetch(`${ base }/api`)).json()
		expect(exact).toEqual({
			path: "/api",
			trace: [ "global-1", "api", "global-2", "route" ],
		})

		const nested = await (await fetch(`${ base }/api/users`)).json()
		expect(nested).toEqual({
			path: "/api/users",
			trace: [ "global-1", "api", "global-2", "route" ],
		})

		// `/apix` must not match the `/api` prefix.
		const boundary = await (await fetch(`${ base }/apix`)).json()
		expect(boundary).toEqual({
			path: "/apix",
			trace: [ "global-1", "global-2", "route" ],
		})
	})

	test("middleware can short-circuit before the handler", async () => {
		let handlerRan = false
		const { base } = await startServer(async (ox) => {
			ox.use(async () => ({ status: 418, body: "short-circuited" }))
			await ox.get("/blocked", () => {
				handlerRan = true
				return "handler"
			})
		})

		const response = await fetch(`${ base }/blocked`)
		expect(response.status).toBe(418)
		expect(await response.text()).toBe("short-circuited")
		expect(handlerRan).toBe(false)
	})

	test("reports thrown handler errors with the default JSON error response", async () => {
		const { base } = await startServer(async (ox) => {
			await ox.get("/boom", () => {
				throw new Error("boom")
			})
		})

		const response = await fetch(`${ base }/boom`)
		expect(response.status).toBe(500)
		expect(response.headers.get("content-type")).toContain("application/json")
		expect(await response.json()).toEqual({ error: "boom" })
	})

	test("routes handler and middleware failures through onError", async () => {
		const { base } = await startServer(async (ox) => {
			ox.onError((err, ctx) => ({
				status: 502,
				body: {
					error: err instanceof Error ? err.message : String(err),
					path: ctx.path,
				},
			}))

			ox.use(async (ctx, next) => {
				if( ctx.path === "/middleware-error" ) {
					throw new Error("middleware boom")
				}
				return next()
			})
			await ox.get("/handler-error", () => {
				throw new Error("handler boom")
			})
			await ox.get("/middleware-error", () => "unreachable")
		})

		const handlerError = await fetch(`${ base }/handler-error`)
		expect(handlerError.status).toBe(502)
		expect(await handlerError.json()).toEqual({
			error: "handler boom",
			path: "/handler-error",
		})

		const middlewareError = await fetch(`${ base }/middleware-error`)
		expect(middlewareError.status).toBe(502)
		expect(await middlewareError.json()).toEqual({
			error: "middleware boom",
			path: "/middleware-error",
		})
	})

	test("rejects calling next() more than once in middleware", async () => {
		const { base } = await startServer(async (ox) => {
			ox.onError((err) => ({
				status: 500,
				body: { error: err instanceof Error ? err.message : String(err) },
			}))
			ox.use(async (_ctx, next) => {
				await next()
				return next()
			})
			await ox.get("/twice", () => "never")
		})

		const response = await fetch(`${ base }/twice`)
		expect(response.status).toBe(500)
		expect(await response.json()).toEqual({
			error: "next() called multiple times in middleware",
		})
	})

	test("custom notFound handlers see the request and run global middleware", async () => {
		const { base } = await startServer<{ trace: string[] }>(async (ox) => {
			ox.use(async (ctx, next) => {
				ctx.set("trace", [ "global" ])
				return next()
			})
			ox.notFound((ctx) => ({
				body: {
					path: ctx.path,
					method: ctx.method,
					role: ctx.query("role") ?? null,
					trace: ctx.get("trace"),
				},
			}))
			await ox.get("/present", () => "ok")
		})

		const response = await fetch(`${ base }/missing?role=admin`)
		expect(response.status).toBe(404)
		expect(await response.json()).toEqual({
			path: "/missing",
			method: "GET",
			role: "admin",
			trace: [ "global" ],
		})
	})

	test("notFound handlers can return plain strings and use the 404 default", async () => {
		const { base } = await startServer(async (ox) => {
			ox.notFound(() => "custom missing")
		})

		const response = await fetch(`${ base }/nothing`)
		expect(response.status).toBe(404)
		expect(response.headers.get("content-type")).toContain("text/plain")
		expect(await response.text()).toBe("custom missing")
	})

	test("enforces the configured maximum body size", async () => {
		const { base } = await startServer(async (ox) => {
			ox.maxBodySize(8)
			await ox.post("/body", (ctx) => ctx.text())
		})

		const allowed = await fetch(`${ base }/body`, {
			method: "POST",
			body: "12345678",
		})
		expect(allowed.status).toBe(200)
		expect(await allowed.text()).toBe("12345678")

		const rejected = await fetch(`${ base }/body`, {
			method: "POST",
			body: "123456789",
		})
		expect(rejected.status).toBe(413)
		expect(await rejected.text()).toBe("Payload Too Large")
	})

	test("returns text, JSON, buffer, and full response shapes", async () => {
		const { base } = await startServer(async (ox) => {
			await ox.get("/text", () => "plain text")
			await ox.get("/json", () => ({ ok: true }))
			await ox.get("/buffer", () => ({
				status: 201,
				body: Buffer.from([ 0x6f, 0x78 ]),
				headers: { "x-buffer": "yes" },
			}))
			await ox.get("/full", () => ({
				status: 202,
				body: "<h1>hi</h1>",
				contentType: "text/html; charset=utf-8",
				headers: { "x-full": "yes" },
			}))
			await ox.get("/primitive", () => 42)
			await ox.get("/nothing", () => undefined)
		})

		const text = await fetch(`${ base }/text`)
		expect(text.status).toBe(200)
		expect(text.headers.get("content-type")).toContain("text/plain")
		expect(await text.text()).toBe("plain text")

		const json = await fetch(`${ base }/json`)
		expect(json.headers.get("content-type")).toContain("application/json")
		expect(await json.json()).toEqual({ ok: true })

		const buffer = await fetch(`${ base }/buffer`)
		expect(buffer.status).toBe(201)
		expect(buffer.headers.get("content-type")).toContain("application/octet-stream")
		expect(buffer.headers.get("x-buffer")).toBe("yes")
		expect(await buffer.text()).toBe("ox")

		const full = await fetch(`${ base }/full`)
		expect(full.status).toBe(202)
		expect(full.headers.get("content-type")).toContain("text/html")
		expect(full.headers.get("x-full")).toBe("yes")
		expect(await full.text()).toBe("<h1>hi</h1>")

		const primitive = await fetch(`${ base }/primitive`)
		expect(await primitive.text()).toBe("42")
		expect(primitive.headers.get("content-type")).toContain("application/json")

		const nothing = await fetch(`${ base }/nothing`)
		expect(await nothing.text()).toBe("null")
	})

	test("reads request cookies and emits Set-Cookie headers", async () => {
		const { base } = await startServer(async (ox) => {
			await ox.get("/cookies", (ctx) => {
				ctx.setCookie("visit", "1", { path: "/", httpOnly: true })
				ctx.deleteCookie("old", { path: "/app" })
				return {
					session: ctx.cookie("session") ?? null,
					theme: ctx.cookie("theme") ?? null,
				}
			})
		})

		const response = await fetch(`${ base }/cookies`, {
			headers: { cookie: "session=hello%20world; theme=dark" },
		})
		expect(await response.json()).toEqual({
			session: "hello world",
			theme: "dark",
		})

		const cookies = response.headers.getSetCookie()
		expect(cookies).toContain("visit=1; Path=/; HttpOnly")
		expect(cookies).toContain(
			"old=; Path=/app; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
		)
	})

	test("serves static files with MIME detection, index fallback, and caching", async () => {
		const root = mkdtempSync(join(tmpdir(), "oxide-js-static-"))
		const publicDir = join(root, "public")
		mkdirSync(join(publicDir, "nested"), { recursive: true })
		writeFileSync(join(publicDir, "index.html"), "<h1>home</h1>")
		writeFileSync(join(publicDir, "app.css"), "body { color: red }")
		writeFileSync(join(publicDir, "nested", "data.json"), '{"ok":true}')
		writeFileSync(join(root, "secret.txt"), "secret")

		try {
			const { base } = await startServer(async (ox) => {
				await ox.static("/assets", publicDir)
			})

			for( const path of [ "/assets", "/assets/" ] ) {
				const response = await fetch(base + path)
				expect(response.status).toBe(200)
				expect(response.headers.get("content-type")).toContain("text/html")
				expect(await response.text()).toBe("<h1>home</h1>")
			}

			const css = await fetch(`${ base }/assets/app.css`)
			expect(css.status).toBe(200)
			expect(css.headers.get("content-type")).toContain("text/css")
			expect(await css.text()).toBe("body { color: red }")

			const nested = await fetch(`${ base }/assets/nested/data.json`)
			expect(nested.status).toBe(200)
			expect(nested.headers.get("content-type")).toContain("application/json")
			expect(await nested.json()).toEqual({ ok: true })

			const missing = await fetch(`${ base }/assets/missing.txt`)
			expect(missing.status).toBe(404)

			const post = await fetch(`${ base }/assets/app.css`, { method: "POST" })
			expect(post.status).toBe(404)

			// The first read is cached until the server restarts.
			writeFileSync(join(publicDir, "app.css"), "changed")
			const cached = await fetch(`${ base }/assets/app.css`)
			expect(await cached.text()).toBe("body { color: red }")
		}
		finally {
			rmSync(root, { recursive: true, force: true })
		}
	})
})
