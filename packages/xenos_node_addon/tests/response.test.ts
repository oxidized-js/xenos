import { describe, expect, test } from "bun:test"
import { toXenosResponse } from "../ts/response.ts"

describe("toXenosResponse", () => {
	test("passes an XenosResponse through unchanged", () => {
		const response = {
			status: 202,
			body: Buffer.from("accepted"),
			contentType: "text/plain",
			headers: [["x-test", "1"]] as Array<[string, string]>,
		}

		expect(toXenosResponse(response)).toBe(response)
	})

	test("wraps strings as UTF-8 text with the default status", () => {
		const response = toXenosResponse("hello")

		expect(response.status).toBe(200)
		expect(response.contentType).toBe("text/plain; charset=utf-8")
		expect(response.body).toEqual(Buffer.from("hello"))
	})

	test("uses the provided default status for strings", () => {
		const response = toXenosResponse("missing", 404)

		expect(response.status).toBe(404)
		expect(response.body).toEqual(Buffer.from("missing"))
	})

	test("wraps buffers with an octet-stream content type", () => {
		const body = Buffer.from([0, 1, 2, 3])
		const response = toXenosResponse({ status: 201, body })

		expect(response.status).toBe(201)
		expect(response.contentType).toBe("application/octet-stream")
		expect(response.body).toBe(body)
	})

	test("normalizes a Buffer FullResponse with object headers", () => {
		// Regression: this used to be mistaken for an already-built
		// XenosResponse, leaving the object headers unconverted.
		const response = toXenosResponse({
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

		expect(toXenosResponse(response)).toBe(response)
	})

	test("wraps string bodies as text and converts headers", () => {
		const response = toXenosResponse({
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
		const response = toXenosResponse({
			status: 200,
			body: "<h1>hi</h1>",
			contentType: "text/html; charset=utf-8",
		})

		expect(response.contentType).toBe("text/html; charset=utf-8")
	})

	test("JSON-encodes object bodies", () => {
		const response = toXenosResponse({
			status: 201,
			body: { ok: true, count: 2 },
		})

		expect(response.status).toBe(201)
		expect(response.contentType).toBe("application/json")
		expect(response.body).toEqual(Buffer.from(JSON.stringify({ ok: true, count: 2 })))
	})

	test("JSON-encodes array and primitive bodies", () => {
		expect(toXenosResponse({ body: [1, 2, 3] }).body).toEqual(
			Buffer.from("[1,2,3]"),
		)
		expect(toXenosResponse({ body: 42 }).body).toEqual(Buffer.from("42"))
		expect(toXenosResponse({ body: true }).body).toEqual(Buffer.from("true"))
		expect(toXenosResponse({ body: null }).body).toEqual(Buffer.from("null"))
	})

	test("treats an absent body as JSON null", () => {
		const response = toXenosResponse({ status: 204 })

		expect(response.status).toBe(204)
		expect(response.contentType).toBe("application/json")
		expect(response.body).toEqual(Buffer.from("null"))
	})

	test("uses the default status for full responses without a status", () => {
		expect(toXenosResponse({ body: "x" }, 418).status).toBe(418)
		expect(toXenosResponse({ headers: { "x": "y" } }, 202).status).toBe(202)
	})

	test("wraps top-level primitives, arrays, null, and undefined", () => {
		expect(toXenosResponse(42).body).toEqual(Buffer.from("42"))
		expect(toXenosResponse(false).body).toEqual(Buffer.from("false"))
		expect(toXenosResponse([1, 2]).body).toEqual(Buffer.from("[1,2]"))
		expect(toXenosResponse(null).body).toEqual(Buffer.from("null"))
		expect(toXenosResponse(undefined).body).toEqual(Buffer.from("null"))
	})

	test("wraps top-level plain objects as JSON", () => {
		const response = toXenosResponse({ ok: true })

		expect(response.status).toBe(200)
		expect(response.contentType).toBe("application/json")
		expect(response.body).toEqual(Buffer.from(JSON.stringify({ ok: true })))
	})
})
