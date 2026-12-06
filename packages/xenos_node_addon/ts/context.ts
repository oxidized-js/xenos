import type { XenosRequest } from "../index.js"
import { parseCookies, serializeCookie } from "./cookies.js"
import type { CookieOptions } from "./types.ts"

export class Context<S extends Record<string, any> = Record<string, any>> {
	readonly method: string
	
	readonly path: string
	
	readonly body: Buffer
	
	readonly state = {} as S
	
	readonly resCookies: string[] = []
	
	private rawParams: Array<[ string, string ]>
	
	private rawQuery: Array<[ string, string ]>
	
	private rawHeaders: Array<[ string, string ]>
	
	private cookiesMap?: Record<string, string>
	
	constructor(req: XenosRequest) {
		this.method = req.method
		this.path = req.path
		this.body = req.body ?? Buffer.alloc(0)
		this.rawParams = req.params
		this.rawQuery = req.query
		this.rawHeaders = req.headers
	}
	
	set<K extends keyof S>(key: K, value: S[K]): void {
		this.state[key] = value
	}
	
	get<K extends keyof S>(key: K): S[K] {
		return this.state[key]
	}
	
	param(name: string): string | undefined {
		return this.rawParams.find(([ k ]) => k === name)?.[1]
	}
	
	query(name: string): string | undefined {
		return this.rawQuery.find(([ k ]) => k === name)?.[1]
	}
	
	header(name: string): string | undefined {
		const lower = name.toLowerCase()
		return this.rawHeaders.find(([ k ]) => k === lower)?.[1]
	}
	
	text(): string {
		return this.body.toString("utf-8")
	}
	
	json<T = unknown>(): T {
		return JSON.parse(this.body.toString("utf-8")) as T
	}
	
	cookie(name: string): string | undefined {
		this.cookiesMap ??= parseCookies(this.header("cookie"))
		return this.cookiesMap[name]
	}
	
	setCookie(name: string, value: string, options?: CookieOptions): void {
		this.resCookies.push(serializeCookie(name, value, options))
	}
	
	deleteCookie(name: string, options?: Pick<CookieOptions, "path" | "domain">): void {
		this.resCookies.push(
			serializeCookie(name, "", {
				path: "/",
				...options,
				maxAge: 0,
				expires: new Date(0),
			}),
		)
	}
}
