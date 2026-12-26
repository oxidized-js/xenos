import { alteraPlugin } from "@synergy-js/rsbuild-plugin-altera"
import { xenosPlugin} from "@synergy-js/rsbuild-plugin-xenos"
import { define } from "rstack"

define.app({
	plugins: [
		alteraPlugin(),
		xenosPlugin({
			clientEntry: "./src/index.tsx",
			serverEntry: "./src/server.ts",
			serverPort: 5555,
			devPort: 3000,
			apiPrefix: "/api"
		}),
	],
})