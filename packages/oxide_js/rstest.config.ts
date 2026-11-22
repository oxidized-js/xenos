import { defineConfig } from "@rstest/core"

export default defineConfig({
	testEnvironment: "node",
	include: [ "tests/**/*.test.ts" ],
	output: {
		externals: ["@oxidized-js/oxide"],
	},
	reporters: "verbose"
})
