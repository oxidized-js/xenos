import {RsdoctorRspackPlugin} from "@rsdoctor/rspack-plugin"
import {define} from "rstack"

define.lib({
	lib: [
		{
			id: "rsbuild-plugin-altera",
			bundle: false,
			dts: true,
			output: {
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
		rspack: {
			plugins: [
				process.env.RSDOCTOR ? new RsdoctorRspackPlugin({port: 8000}) : null,
			],
		},
	},
})
