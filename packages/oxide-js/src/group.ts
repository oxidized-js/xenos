import type { OxideServer } from "./server.js";
import type { Middleware, RouteHandler } from "./types.js";

export class RouteGroup<S extends Record<string, any> = Record<string, any>> {
	private groupMiddlewares: Middleware<S>[] = [];
	
	constructor(
		private readonly app: OxideServer<S>,
		private readonly prefix: string,
		parentMiddlewares: Middleware<S>[] = [],
	) {
		this.groupMiddlewares = [...parentMiddlewares];
	}
	
	use(fn: Middleware<S>): this {
		this.groupMiddlewares.push(fn);
		return this;
	}
	
	async group(
		prefix: string,
		register: (router: RouteGroup<S>) => void | Promise<void>,
	): Promise<this> {
		const cleanSub =
			prefix.endsWith("/") && prefix.length > 1 ? prefix.slice(0, -1) : prefix;
		const joined = this.joinPath(cleanSub);
		await register(new RouteGroup<S>(this.app, joined, this.groupMiddlewares));
		return this;
	}
	
	private joinPath(pattern: string): string {
		if (!pattern || pattern === "/") return this.prefix;
		return pattern.startsWith("/") ? `${this.prefix}${pattern}` : `${this.prefix}/${pattern}`;
	}
	
	on(method: string, pattern: string, ...handlers: [...Middleware<S>[], RouteHandler<S>]) {
		return this.app.on(method, this.joinPath(pattern), ...this.groupMiddlewares, ...handlers);
	}
	
	get(pattern: string, ...handlers: [...Middleware<S>[], RouteHandler<S>]) {
		return this.on("GET", pattern, ...handlers);
	}
	
	post(pattern: string, ...handlers: [...Middleware<S>[], RouteHandler<S>]) {
		return this.on("POST", pattern, ...handlers);
	}
	
	put(pattern: string, ...handlers: [...Middleware<S>[], RouteHandler<S>]) {
		return this.on("PUT", pattern, ...handlers);
	}
	
	patch(pattern: string, ...handlers: [...Middleware<S>[], RouteHandler<S>]) {
		return this.on("PATCH", pattern, ...handlers);
	}
	
	delete(pattern: string, ...handlers: [...Middleware<S>[], RouteHandler<S>]) {
		return this.on("DELETE", pattern, ...handlers);
	}
}
