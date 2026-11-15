import { OxideServer } from "../lib"

const ox = new OxideServer()

await ox.get("/", (_ctx) => ({
    body: "Hi",
}))

await ox.listen(8000)
