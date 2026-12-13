import {XenosServer } from "@oxidized-js/xenos"

type AppState = { userId: string }

const xenos = new XenosServer<AppState>()

xenos.onError((err, ctx) => ({
	status: 500,
	body: { error: err instanceof Error ? err.message : "Failed", path: ctx.path },
}))

await xenos.group("/api/v1", async (v1) => {
	v1.use(async (ctx, next) => {
		ctx.set("userId", "user_123")
		return next()
	})
	
	await v1.get("/me", (ctx) => ({
		userId: ctx.get("userId"),
	}))
})
console.info(`Xenos listening on http://localhost:8000/api/v1/me`)
await xenos.listen(8000)
