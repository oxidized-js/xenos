import { afterAll, beforeAll, describe, expect, test } from "@rstest/core"
import { OxideServer } from "@oxidized-js/oxide"

type AppState = {
	status: number
	trace: string[]
	requestId?: string
}

describe("@oxidized-js/oxide", () => {
	const port = 3457
	const baseUrl = `http://127.0.0.1:${ port }`
	let ox: OxideServer<AppState>
	
	beforeAll(async () => {
		ox = new OxideServer<AppState>()
		
		// Global middleware: initializes per-request state & sets response header
		ox.use(async (ctx, next) => {
			ctx.set("trace", ["mw:start"]);
			ctx.set("requestId", ctx.header("x-request-id") ?? "generated-id");
			return next();
		})
		
		// GET: path params + query params + state
		await ox.get("/users/{id}", (ctx) => {
			const trace = ctx.get("trace")
			trace.push("handler:user")
			return {
				id: ctx.param("id"),
				role: ctx.query("role") ?? "member",
				requestId: ctx.get("requestId"),
				trace,
			}
		})
		
		// POST: JSON body parsing + custom 201 status
		await ox.post("/echo/json", async (ctx) => {
			const payload = ctx.json<{ name: string; count: number }>();
			return { received: payload, ok: true };
		})
		
		// POST: plain text body parsing
		await ox.post("/echo/text", async (ctx) => {
			const body = ctx.text()
			return `text:${ body }`
		})
		
		// Cookies: read incoming Cookie header & emit Set-Cookie attributes
		await ox.get("/cookies", (ctx) => {
			const existing = ctx.cookie("theme") ?? "none"
			ctx.setCookie("sid", "xyz-987", {
				httpOnly: true,
				path: "/",
				sameSite: "Lax",
			})
			return {existing}
		})
		
		// Route group with scoped middleware
		await ox.group("/api/v1", (api) => {
			api.use(async (ctx, next) => {
				ctx.get("trace").push("mw:api-v1")
				return next()
			})
			
			api.get("/status", (ctx) => ({
				healthy: true,
				trace: ctx.get("trace"),
			}))
		})
		
		// Intentional throw to verify error boundary
		await ox.get("/boom", () => {
			throw new Error("intentional handler failure")
		})
		
		ox.onError((err) => {
			return {
				error: err instanceof Error ? err.message : String(err),
				handled: true,
			};
		})
		
		await ox.listen(port)
	})
	
	afterAll(async () => {
		if( typeof (ox as { close?: () => Promise<void> }).close === "function" ) {
			await (ox as unknown as { close: () => Promise<void> }).close()
		}
	})
	
	test("resolves compiled dist/index.js entrypoint instead of src/", () => {
		const resolved = import.meta.resolve("@oxidized-js/oxide")
		expect(resolved).toMatch(/\/dist\/index\.js$/)
	})
	
	test("handles GET params, query strings, headers, and context state", async () => {
		const res = await fetch(`${ baseUrl }/users/42?role=admin`, {
			headers: {"x-request-id": "req-99"},
		})
		
		expect(res.status).toBe(200)
		expect(res.headers.get("x-powered-by")).toBe("oxide")
		expect(await res.json()).toEqual({
			id: "42",
			role: "admin",
			requestId: "req-99",
			trace: [ "mw:start", "handler:user" ],
		})
	})
	
	test("parses POST JSON payloads and respects custom status codes", async () => {
		const res = await fetch(`${ baseUrl }/echo/json`, {
			method: "POST",
			headers: {"content-type": "application/json"},
			body: JSON.stringify({name: "oxide", count: 3}),
		})
		
		expect(res.status).toBe(201)
		expect(await res.json()).toEqual({
			received: {name: "oxide", count: 3},
			ok: true,
		})
	})
	
	test("parses POST plain text bodies", async () => {
		const res = await fetch(`${ baseUrl }/echo/text`, {
			method: "POST",
			headers: {"content-type": "text/plain"},
			body: "hello world",
		})
		
		expect(res.status).toBe(200)
		expect(await res.text()).toBe("text:hello world")
	})
	
	test("reads request cookies and sets response Set-Cookie headers", async () => {
		const res = await fetch(`${ baseUrl }/cookies`, {
			headers: {cookie: "theme=dark; other=1"},
		})
		
		expect(res.status).toBe(200)
		expect(await res.json()).toEqual({existing: "dark"})
		
		const setCookie = res.headers.get("set-cookie") ?? ""
		expect(setCookie).toContain("sid=xyz-987")
		expect(setCookie).toContain("HttpOnly")
		expect(setCookie).toContain("Path=/")
	})
	
	test("executes grouped routes and nested middleware in order", async () => {
		const res = await fetch(`${ baseUrl }/api/v1/status`)
		
		expect(res.status).toBe(200)
		expect(await res.json()).toEqual({
			healthy: true,
			trace: [ "mw:start", "mw:api-v1" ],
		})
	})
	
	test("returns 404 for unknown routes without hanging", async () => {
		const res = await fetch(`${ baseUrl }/does-not-exist`)
		expect(res.status).toBe(404)
	})
	
	test("catches thrown errors via onError and keeps server alive", async () => {
		const errRes = await fetch(`${ baseUrl }/boom`)
		expect(errRes.status).toBe(500)
		expect(await errRes.json()).toEqual({
			error: "intentional handler failure",
			handled: true,
		})
		
		// Confirm server continues serving subsequent requests normally
		const okRes = await fetch(`${ baseUrl }/api/v1/status`)
		expect(okRes.status).toBe(200)
	})
})
