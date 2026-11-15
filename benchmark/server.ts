import { Oxide } from "../lib.js"
const ox = new Oxide()


await ox.get("/", () => ({ body: "Hi" }))
await ox.listen(8888)

Bun.$`oha -z 10s -c 100 http://0.0.0.0:8000`
process.exit(0)
