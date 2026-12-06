import { describe, expect, test } from "bun:test"
import { RouteGroup } from "../ts/group.ts"
import type { XenosServer } from "../ts/server.ts"
import type { Middleware, RouteHandler } from "../ts/types.ts"

type Registration = {
	method: string
	pattern: string
	handlers: unknown[]
}

class FakeServer {
	readonly registrations: Registration[] = []

	on(method: string, pattern: string, ...handlers: unknown[]): Promise<void> {
		this.registrations.push({ method, pattern, handlers })
		return Promise.resolve()
	}
}

function setup(prefix = "/api") {
	const server = new FakeServer()
	const group = new RouteGroup(
		server as unknown as XenosServer,
		prefix,
	)
	return { server, group }
}

const handler: RouteHandler = () => "ok"
const middleware: Middleware = (_ctx, next) => next()
const otherMiddleware: Middleware = async (_ctx, next) => next()

describe("RouteGroup", () => {
	test("joins absolute, relative, and root patterns", () => {
		const { server, group } = setup("/api")

		group.get("/users", handler)
		group.get("health", handler)
		group.get("/", handler)
		group.get("", handler)

		expect(server.registrations.map((entry) => entry.pattern)).toEqual([
			"/api/users",
			"/api/health",
			"/api",
			"/api",
		])
	})

	test("uses the registration method for each verb", () => {
		const { server, group } = setup("")

		group.get("/a", handler)
		group.post("/b", handler)
		group.put("/c", handler)
		group.patch("/d", handler)
		group.delete("/e", handler)
		group.on("OPTIONS", "/f", handler)

		expect(server.registrations.map((entry) => entry.method)).toEqual([
			"GET",
			"POST",
			"PUT",
			"PATCH",
			"DELETE",
			"OPTIONS",
		])
		expect(server.registrations.map((entry) => entry.pattern)).toEqual([
			"/a",
			"/b",
			"/c",
			"/d",
			"/e",
			"/f",
		])
	})

	test("prepends group middleware in registration order", () => {
		const { server, group } = setup()
		group.use(middleware)
		group.use(otherMiddleware)

		group.get("/users", handler)

		const registration = server.registrations[0]
		expect(registration.handlers).toEqual([
			middleware,
			otherMiddleware,
			handler,
		])
	})

	test("places group middleware before route middleware and handler", () => {
		const { server, group } = setup()
		group.use(middleware)

		group.get("/users", otherMiddleware, handler)

		expect(server.registrations[0].handlers).toEqual([
			middleware,
			otherMiddleware,
			handler,
		])
	})

	test("inherits parent middleware in nested groups", () => {
		const { server, group } = setup("/api/v1")
		group.use(middleware)

		let nested: RouteGroup | undefined
		void group.group("/admin", (router) => {
			nested = router
			router.use(otherMiddleware)
			router.get("/users", handler)
		})

		expect(nested).toBeDefined()
		expect(server.registrations[0].pattern).toBe("/api/v1/admin/users")
		expect(server.registrations[0].handlers).toEqual([
			middleware,
			otherMiddleware,
			handler,
		])
	})

	test("joins nested relative prefixes", async () => {
		const { server, group } = setup("/api")

		await group.group("v2/", async (router) => {
			router.post("users/{id}", handler)
		})

		expect(server.registrations[0].pattern).toBe("/api/v2/users/{id}")
	})

	test("does not mutate a parent group's middleware list when nesting", async () => {
		const { server, group } = setup()
		group.use(middleware)

		await group.group("/v1", (router) => {
			router.use(otherMiddleware)
			router.get("/inside", handler)
		})
		group.get("/outside", handler)

		expect(server.registrations[0].handlers).toEqual([
			middleware,
			otherMiddleware,
			handler,
		])
		expect(server.registrations[1].handlers).toEqual([middleware, handler])
	})
})
