import { describe, it, beforeAll, afterAll } from "bun:test"
import {type Server } from "bun"
import { OxideClient } from "../lib"

let server: Server<unknown>
const oxideClient = new OxideClient({baseUrl: "http://localhost:8000"})

beforeAll(async () => {
	server = Bun.serve({
		port: 8000,
		routes: {
			"/": {
				GET: () => new Response("It worked")
			}
		}
	})
})

describe("Oxide Client", () => {
	it("should sen a get request to localhost", async () => {
		await oxideClient.get("/")
	})
})

afterAll(async() => await server.stop(true))