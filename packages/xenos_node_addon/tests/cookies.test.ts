import { describe, expect, test } from "bun:test"
import { parseCookies, serializeCookie } from "../ts/cookies.ts"

describe("parseCookies", () => {
	test("returns an empty object for missing or empty headers", () => {
		expect(parseCookies()).toEqual({})
		expect(parseCookies("")).toEqual({})
	})

	test("parses multiple cookies and trims whitespace", () => {
		expect(parseCookies("theme=dark; session=abc123;  spaced = value ")).toEqual({
			theme: "dark",
			session: "abc123",
			spaced: "value",
		})
	})

	test("keeps '=' characters inside values", () => {
		expect(parseCookies("token=a=b=c")).toEqual({token: "a=b=c"})
	})

	test("skips malformed segments and empty names", () => {
		expect(parseCookies("flag; =empty-name; valid=yes")).toEqual({valid: "yes"})
	})

	test("decodes percent-encoded values", () => {
		expect(parseCookies("name=hello%20world; unicode=%E2%9C%93")).toEqual({
			name: "hello world",
			unicode: "✓",
		})
	})

	test("falls back to the raw value when percent decoding fails", () => {
		expect(parseCookies("broken=%E0%A4%A")).toEqual({broken: "%E0%A4%A"})
	})

	test("uses the last value when a name appears twice", () => {
		expect(parseCookies("a=1; a=2")).toEqual({a: "2"})
	})
})

describe("serializeCookie", () => {
	test("serializes a basic cookie without options", () => {
		expect(serializeCookie("session", "abc")).toBe("session=abc")
	})

	test("encodes names and values", () => {
		expect(serializeCookie("hello world", "a=b; c")).toBe(
			"hello%20world=a%3Db%3B%20c",
		)
	})

	test("emits all supported attributes in a stable order", () => {
		const expires = new Date("2026-01-02T03:04:05.000Z")

		expect(
			serializeCookie("sid", "xyz", {
				path: "/app",
				domain: "example.com",
				maxAge: 60.9,
				expires,
				httpOnly: true,
				secure: true,
				sameSite: "Lax",
			}),
		).toBe(
			"sid=xyz; Path=/app; Domain=example.com; Max-Age=60; " +
			`Expires=${ expires.toUTCString() }; HttpOnly; Secure; SameSite=Lax`,
		)
	})

	test("supports individual attributes", () => {
		expect(serializeCookie("a", "1", {path: "/"})).toBe("a=1; Path=/")
		expect(serializeCookie("a", "1", {domain: "example.com"})).toBe(
			"a=1; Domain=example.com",
		)
		expect(serializeCookie("a", "1", {maxAge: 0})).toBe("a=1; Max-Age=0")
		expect(serializeCookie("a", "1", {httpOnly: true})).toBe("a=1; HttpOnly")
		expect(serializeCookie("a", "1", {secure: true})).toBe("a=1; Secure")
		expect(serializeCookie("a", "1", {sameSite: "Strict"})).toBe(
			"a=1; SameSite=Strict",
		)
	})

	test("floors fractional max-age values", () => {
		expect(serializeCookie("a", "1", {maxAge: 1.9})).toBe("a=1; Max-Age=1")
		expect(serializeCookie("a", "1", {maxAge: 0.9})).toBe("a=1; Max-Age=0")
	})

	test("does not emit HttpOnly unless requested", () => {
		// Regression: the old switch-based implementation always added it.
		expect(serializeCookie("a", "1", {path: "/"})).not.toContain("HttpOnly")
	})
})
