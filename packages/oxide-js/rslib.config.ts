//@ts-nocheck
import {defineConfig } from "@rslib/core"

export default defineConfig({
	lib: [
		{
			id: "oxide-js",
			dts: {
				autoExtension: true,
				distPath: "dist"
			},
			bundle: false,
			source: {
				entry: {
					index: ["src/**"]
				}
			},
			output: {
				cleanDistPath: true,
				target: "node"
			},
			syntax: "esnext"
		}
	]
})