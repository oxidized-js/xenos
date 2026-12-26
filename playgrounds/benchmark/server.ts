import { XenosServer } from "@oxidized-js/xenos"
const ox = new XenosServer()

await ox.get("/", () => ({ body: Buffer.from("hi") }))
await ox.listen(8888)

//await Bun.$`oha -z 10s -c 100 http://0.0.0.0:8888`
await Bun.$`wrk -t8 -c256 http://localhost:8888`
process.exit(0)

// 95,602 requests/sec with a 100% success rate and 1.71ms p99