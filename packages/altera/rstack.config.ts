// import {RsdoctorRspackPlugin} from "@rsdoctor/rspack-plugin"
import {resolve} from "node:path"
import {define} from "rstack"
import {runTransform} from "./src/compiler/index.ts"

define.lib({
	lib: [
		{
			id: "altera",
			bundle: false,
			dts: true,
			output: {
				autoExternal: {
					devDependencies: true,
				},
				target: "web",
				minify: true,
			},
			source: {
				entry: {
					index: ["src/**"],
				},
			},
		},
	],
	tools: {
		swc: {
			jsc: {
				transform: {
					react: {
						runtime: "automatic",
						importSource: "@synergy-js/altera",
						throwIfNamespace: false,
					},
				},
			},
		},
		// rspack: {
		// 	plugins: [
		// 		process.env.RSDOCTOR ? new RsdoctorRspackPlugin({port: 8000}) : null,
		// 	],
		// },
	},
})
define.test({
	hideSkippedTests: true,
	disableConsoleIntercept: true,
	globals: true,
	testEnvironment: "happy-dom",
	plugins: [
		{
			name: "altera-jsx-transform",
			setup({transform}) {
				//@ts-ignore
				transform({test: /\.tsx$/}, ({code, resource}) => runTransform(code, resource))
			},
		},
	],
	tools: {
		swc: {
			jsc: {
				transform: {
					react: {
						runtime: "automatic",
						importSource: resolve(import.meta.dirname, "src/web"),
						throwIfNamespace: false,
					},
				},
			},
		},
	},
})
