import { existsSync, readFileSync } from "node:fs"
import { XenosServer } from "@oxidized-js/xenos"

const app = new XenosServer()
const port = Number(process.env.PORT ?? 5555)

//await app.get("/api/health", () => ({ ok: true }))

if (existsSync("./dist/client/index.html")) {
	const indexHtml = readFileSync("./dist/client/index.html", "utf-8")
	await app.static("/static", "./dist/client/static")
	await app.get("/*", () => ({
		status: 200,
		contentType: "text/html; charset=utf-8",
		body: indexHtml,
	}))
}

await app.group("/api", async (router) => {
	await router.get("/health", () =>  ({ ok: true }))
})

await app.listen(port)
