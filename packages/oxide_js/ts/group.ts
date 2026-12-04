import type { OxideServer } from "./server.ts"
import type { Middleware, RouteHandler } from "./types.ts"

export class RouteGroup<S extends Record<string, any> = Record<string, any>> {
	private readonly _groupMiddlewares: Middleware<S>[] = []
	
	constructor(
		private readonly _server: OxideServer<S>,
		private readonly _prefix: string,
		parentMiddlewares: Middleware<S>[] = [],
	) {
		this._groupMiddlewares = [ ...parentMiddlewares ]
	}
	
	use(fn: Middleware<S>): this {
		this._groupMiddlewares.push(fn)
		return this
	}
	
	async group(prefix: string, register: (router: RouteGroup<S>) => void | Promise<void>): Promise<this> {
		const cleanSub = prefix.endsWith("/") && prefix.length > 1 ? prefix.slice(0, -1) : prefix
		const joined = this.joinPath(cleanSub)
		await register(new RouteGroup<S>(this._server, joined, this._groupMiddlewares))
		return this
	}
	
	private joinPath(pattern: string): string {
		if( !pattern || pattern === "/" ) {
			return this._prefix
		}
		return pattern.startsWith("/") ? `${ this._prefix }${ pattern }` : `${ this._prefix }/${ pattern }`
	}
	
	on(method: string, pattern: string, ...handlers: [ ...Middleware<S>[], RouteHandler<S> ]) {
		return this._server.on(method, this.joinPath(pattern), ...this._groupMiddlewares, ...handlers)
	}
	
	get(pattern: string, ...handlers: [ ...Middleware<S>[], RouteHandler<S> ]) {
		return this.on("GET", pattern, ...handlers)
	}
	
	post(pattern: string, ...handlers: [ ...Middleware<S>[], RouteHandler<S> ]) {
		return this.on("POST", pattern, ...handlers)
	}
	
	put(pattern: string, ...handlers: [ ...Middleware<S>[], RouteHandler<S> ]) {
		return this.on("PUT", pattern, ...handlers)
	}
	
	patch(pattern: string, ...handlers: [ ...Middleware<S>[], RouteHandler<S> ]) {
		return this.on("PATCH", pattern, ...handlers)
	}
	
	delete(pattern: string, ...handlers: [ ...Middleware<S>[], RouteHandler<S> ]) {
		return this.on("DELETE", pattern, ...handlers)
	}
}
