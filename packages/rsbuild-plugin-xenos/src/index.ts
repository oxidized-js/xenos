import type { RsbuildPlugin } from "@rsbuild/core"
import { ChildProcess, spawn } from "node:child_process"

export interface XenosPluginOptions {
	clientEntry: string
	clientPlugins?: RsbuildPlugin[]
	serverEntry: string
	serverPlugins?: RsbuildPlugin[]
	serverPort: number
	devPort: number
	apiPrefix: string
}

export const xenosPlugin = (options: XenosPluginOptions): RsbuildPlugin => ({
	name: "synergy:xenos",
	
	setup({modifyRsbuildConfig, onCloseDevServer, onDevCompileDone}) {
		
		let serverProc: ChildProcess | null = null
		
		modifyRsbuildConfig((config, { mergeRsbuildConfig }) => {
			return mergeRsbuildConfig(config, {
				server: {
					port: options.devPort,
					proxy: {
						[options.apiPrefix]: {
							target: `http://127.0.0.1:${options.serverPort}`,
							ws: true,
							agent: false
						},
					},
				},
				dev: {
					writeToDisk: true,
				},
				environments: {
					client: {
						plugins: options.clientPlugins ?? [],
						source: { entry: { index: options.clientEntry } },
						output: {
							target: "web",
							distPath: { root: "dist/client" },
						},
					},
					server: {
						plugins: options.serverPlugins ?? [],
						source: { entry: { index: options.serverEntry } },
						output: {
							target: "node",
							distPath: { root: "dist/server" },
							externals: ["@synergy-js/xenos", /\.node$/],
						},
					},
				},
			})
		})
		
		onDevCompileDone(() => {
			serverProc?.kill()
			serverProc = spawn(process.execPath, ["./dist/server/index.js"], {
				stdio: "inherit",
				env: { ...process.env, PORT: String(options.serverPort) },
			})
		})

		onCloseDevServer(() => {
			serverProc?.kill()
			serverProc = null
		})
	},
})
