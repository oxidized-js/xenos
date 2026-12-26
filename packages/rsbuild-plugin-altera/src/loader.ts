import {runTransform} from "@synergy-js/altera"
import {type Rspack} from "@rsbuild/core"

export default function alteraLoader(
	this: Pick<Rspack.LoaderContext, "resourcePath" | "callback">,
	source: string,
): void {
	const {code, map} = runTransform(source, this.resourcePath)
	this.callback(null, code, map.toString())
}