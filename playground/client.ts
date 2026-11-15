import { OxideClient} from "../lib"

const oxc = new OxideClient()

const result = await oxc.get("https://example.com")
console.log(result.text())