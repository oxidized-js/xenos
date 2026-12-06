import { describe, expect, test } from "bun:test"
import { toOxideResponse } from "../ts/response.ts"

describe("toOxideResponse", () => {
	test("passes an OxideResponse through unchanged", () => {
		const response = {
			status: 202,
			body: Buffer.from("accepted"),
			contentType: "text/plain",
			headers: [["x-test", "1"]] as Array<[string, string]>,
		}

		expect(toOxideResponse(response)).toBe(response)
	})

	test("wraps strings as UTF-8 text with the default status", () => {
		const response = toOxideResponse("hello")

		expect(response.status).toBe(200)
		expect(response.contentType).toBe("text/plain; charset=utf-8")
		expect(response.body).toEqual(Buffer.from("hello"))
	})

	test("uses the provided default status for strings", () => {
		const response = toOxideResponse("missing", 404)

		expect(response.status).toBe(404)
		expect(response.body).toEqual(Buffer.from("missing"))
	})

	test("wraps buffers with an octet-stream content type", () => {
		const body = Buffer.from([0, 1, 2, 3])
		const response = toOxideResponse({ status: 201, body })

		expect(response.status).toBe(201)
		expect(response.contentType).toBe("application/octet-stream")
		expect(response.body).toBe(body)
	})

	test("normalizes a Buffer FullResponse with object headers", () => {
		// Regression: this used to be mistaken for an already-built
		// OxideResponse, leaving the object headers unconverted.
		const response = toOxideResponse({
			status: 201,
			body: Buffer.from("raw"),
			headers: { "X-Test": "yes" },
		})

		expect(response.status).toBe(201)
		expect(response.contentType).toBe("application/octet-stream")
		expect(response.headers).toEqual([["X-Test", "yes"]])
		expect(response.body).toEqual(Buffer.from("raw"))
	})

	test("passes through an already-normalized Buffer response without headers", () => {
		const response = {
			status: 200,
			body: Buffer.from("json"),
			contentType: "application/json",
		}

		expect(toOxideResponse(response)).toBe(response)
	})

	test("wraps string bodies as text and converts headers", () => {
		const response = toOxideResponse({
			status: 200,
			body: "plain",
			headers: { "X-Test": "yes", "X-Other": "no" },
		})

		expect(response.status).toBe(200)
		expect(response.contentType).toBe("text/plain; charset=utf-8")
		expect(response.body).toEqual(Buffer.from("plain"))
		expect(response.headers).toEqual([
			["X-Test", "yes"],
			["X-Other", "no"],
		])
	})

	test("respects an explicit content type", () => {
		const response = toOxideResponse({
			status: 200,
			body: "<h1>hi</h1>",
			contentType: "text/html; charset=utf-8",
		})

		expect(response.contentType).toBe("text/html; charset=utf-8")
	})

	test("JSON-encodes object bodies", () => {
		const response = toOxideResponse({
			status: 201,
			body: { ok: true, count: 2 },
		})

		expect(response.status).toBe(201)
		expect(response.contentType).toBe("application/json")
		expect(response.body).toEqual(Buffer.from(JSON.stringify({ ok: true, count: 2 })))
	})

	test("JSON-encodes array and primitive bodies", () => {
		expect(toOxideResponse({ body: [1, 2, 3] }).body).toEqual(
			Buffer.from("[1,2,3]"),
		)
		expect(toOxideResponse({ body: 42 }).body).toEqual(Buffer.from("42"))
		expect(toOxideResponse({ body: true }).body).toEqual(Buffer.from("true"))
		expect(toOxideResponse({ body: null }).body).toEqual(Buffer.from("null"))
	})

	test("treats an absent body as JSON null", () => {
		const response = toOxideResponse({ status: 204 })

		expect(response.status).toBe(204)
		expect(response.contentType).toBe("application/json")
		expect(response.body).toEqual(Buffer.from("null"))
	})

	test("uses the default status for full responses without a status", () => {
		expect(toOxideResponse({ body: "x" }, 418).status).toBe(418)
		expect(toOxideResponse({ headers: { "x": "y" } }, 202).status).toBe(202)
	})

	test("wraps top-level primitives, arrays, null, and undefined", () => {
		expect(toOxideResponse(42).body).toEqual(Buffer.from("42"))
		expect(toOxideResponse(false).body).toEqual(Buffer.from("false"))
		expect(toOxideResponse([1, 2]).body).toEqual(Buffer.from("[1,2]"))
		expect(toOxideResponse(null).body).toEqual(Buffer.from("null"))
		expect(toOxideResponse(undefined).body).toEqual(Buffer.from("null"))
	})

	test("wraps top-level plain objects as JSON", () => {
		const response = toOxideResponse({ ok: true })

		expect(response.status).toBe(200)
		expect(response.contentType).toBe("application/json")
		expect(response.body).toEqual(Buffer.from(JSON.stringify({ ok: true })))
	})
})
