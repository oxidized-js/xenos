import { Server, type XenosRequest, type XenosResponse } from "../index.js"
import { Context } from "./context.js"
import { RouteGroup } from "./group.js"
import { toXenosResponse } from "./response.js"
import type {
	ErrorHandler,
	Middleware,
	MountedMiddleware,
	RouteHandler,
} from "./types.ts"

export class XenosServer<S extends Record<string, any> = Record<string, any>> {
	/**
	 * Xenos native server instance
	 */
	private _xenos = new Server()
	
	/**
	 * Route middleware
	 */
	private _middlewares: MountedMiddleware[] = []
	
	/**
	 * Optional error handler
	 */
	private _errorHandler?: ErrorHandler<S>
	
	private _pendingSetup: Promise<void>[] = []
	
	maxBodySize(bytes: number): this {
		this._pendingSetup.push(this._xenos.setMaxBodySize(bytes))
		return this
	}
	
	notFound(handler: RouteHandler<S>): this {
		const task = this._xenos.setNotFound((rawReq) =>
			this.executePipeline(rawReq, handler, [], 404),
		)
		this._pendingSetup.push(task)
		return this
	}
	
	onError(handler: ErrorHandler<S>): this {
		this._errorHandler = handler
		return this
	}
	
	use(fn: Middleware<S>): this
	use(prefix: string, fn: Middleware<S>): this
	use(prefixOrFn: string | Middleware<S>, maybeFn?: Middleware<S>): this {
		if( typeof prefixOrFn === "function" ) {
			this._middlewares.push({fn: prefixOrFn})
		}
		else if( maybeFn ) {
			const cleanPrefix =
				prefixOrFn.endsWith("/") && prefixOrFn.length > 1
				? prefixOrFn.slice(0, -1)
				: prefixOrFn
			this._middlewares.push({prefix: cleanPrefix, fn: maybeFn})
		}
		return this
	}
	
	async group(prefix: string, register: (router: RouteGroup<S>) => void | Promise<void>): Promise<this> {
		const cleanPrefix = prefix.endsWith("/") && prefix.length > 1 ? prefix.slice(0, -1) : prefix
		await register(new RouteGroup<S>(this, cleanPrefix))
		return this
	}
	
	on(method: string, pattern: string, ...handlers: [ ...Middleware<S>[], RouteHandler<S> ]): Promise<void> {
		const handler = handlers.pop() as RouteHandler<S>
		const routeMiddlewares = handlers as Middleware<S>[]
		
		const task = this._xenos.route(method.toUpperCase(), pattern, (rawReq) =>
			this.executePipeline(rawReq, handler, routeMiddlewares, 200),
		)
		
		this._pendingSetup.push(task)
		return task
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
	
	static(urlPrefix: string, folderPath: string): Promise<void> {
		const task = this._xenos.serveStatic(urlPrefix, folderPath)
		this._pendingSetup.push(task)
		return task
	}
	
	async listen(port: number) {
		await Promise.all(this._pendingSetup)
		this._pendingSetup = []
		
		await this._xenos.listen(port)
		console.log(`Server listening on http://localhost:${ port }`)
	}
	
	private async executePipeline(
		rawReq: XenosRequest,
		handler: RouteHandler<S>,
		routeMiddlewares: Middleware<S>[],
		defaultStatus: number,
	): Promise<XenosResponse> {
		const ctx = new Context<S>(rawReq)
		
		const chain: Middleware<S>[] = []
		for( const m of this._middlewares ) {
			if( !m.prefix || ctx.path === m.prefix || ctx.path.startsWith(m.prefix + "/") ) {
				chain.push(m.fn)
			}
		}
		if( routeMiddlewares.length > 0 ) {
			chain.push(...routeMiddlewares)
		}
		
		let finalRes: XenosResponse
		try {
			if( chain.length === 0 ) {
				finalRes = toXenosResponse(await handler(ctx), defaultStatus)
			}
			else {
				let index = -1
				const dispatch = async (i: number): Promise<XenosResponse> => {
					if( i <= index ) {
						throw new Error("next() called multiple times in middleware")
					}
					index = i
					
					if( i === chain.length ) {
						return toXenosResponse(await handler(ctx), defaultStatus)
					}
					
					const res = await chain[i](ctx, () => dispatch(i + 1))
					return toXenosResponse(res, defaultStatus)
				}
				
				finalRes = await dispatch(0)
			}
		}
		catch( err ) {
			if( this._errorHandler ) {
				finalRes = toXenosResponse(await this._errorHandler(err, ctx), 500)
			}
			else {
				const message = err instanceof Error ? err.message : "Internal Server Error"
				finalRes = {
					status: 500,
					contentType: "application/json",
					body: Buffer.from(JSON.stringify({error: message})),
				}
			}
		}
		
		if( ctx.resCookies.length > 0 ) {
			finalRes.cookies = [ ...(finalRes.cookies ?? []), ...ctx.resCookies ]
		}
		
		return finalRes
	}
}
