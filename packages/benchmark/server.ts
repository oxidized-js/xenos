import { OxideServer } from "@oxidized-js/oxide"
const ox = new OxideServer()

await ox.get("/", () => ({ body: Buffer.from("hi") }))
await ox.listen(8888)

//await Bun.$`oha -z 10s -c 100 http://0.0.0.0:8888`
//process.exit(0)

// 95,602 requests/sec with a 100% success rate and 1.71ms p99