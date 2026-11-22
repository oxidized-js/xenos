import { OxideServer } from "@oxidized-js/oxide"

type AppState = { userId: string }

const ox = new OxideServer<AppState>()

ox.onError((err, ctx) => ({
	status: 500,
	body: { error: err instanceof Error ? err.message : "Failed", path: ctx.path },
}))

await ox.group("/api/v1", async (v1) => {
	v1.use(async (ctx, next) => {
		ctx.set("userId", "user_123")
		return next()
	})
	
	await v1.get("/me", (ctx) => ({
		userId: ctx.get("userId"),
	}))
})
await ox.listen(8000)
