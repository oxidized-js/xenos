import { describe, expect, test } from "bun:test"
import { Context } from "../ts/context.ts"
import type { XenosRequest } from "../index.js"

const makeRequest = (overrides: Partial<XenosRequest> = {}): XenosRequest => {
	return {
		method: "GET",
		path: "/users/42",
		params: [],
		query: [],
		headers: [],
		body: undefined,
		...overrides,
	} as XenosRequest
}

const makeContext = (overrides: Partial<XenosRequest> = {}): Context => {
	return new Context(makeRequest(overrides))
}

describe("Context", () => {
	test("copies request data and defaults a missing body to an empty buffer", () => {
		const ctx = makeContext({
			method: "POST",
			path: "/items",
			body: Buffer.from("hello"),
		})

		expect(ctx.method).toBe("POST")
		expect(ctx.path).toBe("/items")
		expect(ctx.body).toEqual(Buffer.from("hello"))

		const empty = makeContext()
		expect(empty.body).toBeInstanceOf(Buffer)
		expect(empty.body.length).toBe(0)
	})

	test("stores request-scoped state with set/get", () => {
		type State = { user?: string; count: number }
		const ctx = makeContext() as Context<State>

		ctx.set("count", 1)
		ctx.set("user", "oxide")

		expect(ctx.get("count")).toBe(1)
		expect(ctx.get("user")).toBe("oxide")
		expect(ctx.state).toEqual({ count: 1, user: "oxide" })
	})

	test("returns the first path param and undefined for unknown names", () => {
		const ctx = makeContext({
			params: [
				["id", "42"],
				["id", "ignored"],
				["post", "7"],
			],
		})

		expect(ctx.param("id")).toBe("42")
		expect(ctx.param("post")).toBe("7")
		expect(ctx.param("missing")).toBeUndefined()
	})

	test("returns the first query value and leaves names case-sensitive", () => {
		const ctx = makeContext({
			query: [
				["role", "admin"],
				["role", "member"],
				["tag", "a b"],
			],
		})

		expect(ctx.query("role")).toBe("admin")
		expect(ctx.query("tag")).toBe("a b")
		expect(ctx.query("Role")).toBeUndefined()
		expect(ctx.query("missing")).toBeUndefined()
	})

	test("looks headers up case-insensitively", () => {
		const ctx = makeContext({
			headers: [
				["x-request-id", "abc"],
				["content-type", "application/json"],
			],
		})

		expect(ctx.header("x-request-id")).toBe("abc")
		expect(ctx.header("X-Request-Id")).toBe("abc")
		expect(ctx.header("CONTENT-TYPE")).toBe("application/json")
		expect(ctx.header("missing")).toBeUndefined()
	})

	test("decodes the body as text", () => {
		const ctx = makeContext({ body: Buffer.from("héllo ✓", "utf-8") })
		expect(ctx.text()).toBe("héllo ✓")
	})

	test("parses the body as JSON", () => {
		const ctx = makeContext({
			body: Buffer.from(JSON.stringify({ ok: true, items: [1, 2] })),
		})

		expect(ctx.json<{ ok: boolean; items: number[] }>()).toEqual({
			ok: true,
			items: [1, 2],
		})
	})

	test("throws when the body is not valid JSON", () => {
		const ctx = makeContext({ body: Buffer.from("not json") })
		expect(() => ctx.json()).toThrow()
	})

	test("parses request cookies and caches the parsed map", () => {
		const ctx = makeContext({
			headers: [["cookie", "theme=dark; session=hello%20world; broken=%E0%A4%A"]],
		})

		expect(ctx.cookie("theme")).toBe("dark")
		expect(ctx.cookie("session")).toBe("hello world")
		expect(ctx.cookie("broken")).toBe("%E0%A4%A")
		expect(ctx.cookie("missing")).toBeUndefined()

		// Mutating the source header after the first lookup must not change the cache.
		ctx["rawHeaders"][0][1] = "theme=light"
		expect(ctx.cookie("theme")).toBe("dark")
	})

	test("setCookie serializes and queues cookies in order", () => {
		const ctx = makeContext()

		ctx.setCookie("session", "a=b; c")
		ctx.setCookie("theme", "dark", {
			path: "/",
			domain: "example.com",
			maxAge: 60.9,
			httpOnly: true,
			secure: true,
			sameSite: "Lax",
		})

		expect(ctx.resCookies).toHaveLength(2)
		expect(ctx.resCookies[0]).toBe("session=a%3Db%3B%20c")
		expect(ctx.resCookies[1]).toBe(
			"theme=dark; Path=/; Domain=example.com; Max-Age=60; " +
			"HttpOnly; Secure; SameSite=Lax",
		)
	})

	test("deleteCookie expires the cookie immediately", () => {
		const ctx = makeContext()

		ctx.deleteCookie("session")
		ctx.deleteCookie("scoped", { path: "/app", domain: "example.com" })

		expect(ctx.resCookies[0]).toBe(
			"session=; Path=/; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
		)
		expect(ctx.resCookies[1]).toBe(
			"scoped=; Path=/app; Domain=example.com; Max-Age=0; " +
			"Expires=Thu, 01 Jan 1970 00:00:00 GMT",
		)
	})
})
