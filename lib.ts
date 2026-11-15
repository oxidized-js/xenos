import { Server, OxideResponse, OxideRequest, Client, FetchResponse } from "./index.js"

export interface Ctx extends OxideRequest {
    text(): string

    json<T = unknown>(): T

    header(name: string): string | undefined
}

export interface FullResponse {
    status?: number
    headers?: Record<string, string>
    body?: string | object | Buffer
    contentType?: string
}


export type HandlerResult = string | object | FullResponse
export type RouteHandler = (ctx: Ctx) => Promise<HandlerResult> | HandlerResult

export class OxideServer {
    private oxide = new Server()

    async on(method: string, pattern: string, handler: RouteHandler) {
        await this.oxide.route(method.toUpperCase(), pattern, async (rawReq): Promise<OxideResponse> => {
            const ctx: Ctx = {
                ...rawReq,
                text: () => rawReq.body.toString("utf-8"),
                json: <T = unknown>() => JSON.parse(rawReq.body.toString("utf-8")) as T,
                header: (name: string) => rawReq.headers[name.toLowerCase()],
            }

            const result = await handler(ctx)

            if (typeof result === "string") {
                return {
                    status: 200,
                    contentType: "text/plain; charset=utf-8",
                    body: Buffer.from(result),
                }
            }

            if (result && typeof result === "object" && ("status" in result || "body" in result || "headers" in result)) {
                const res = result as FullResponse
                const status = res.status ?? 200

                if (Buffer.isBuffer(res.body)) {
                    return {
                        status,
                        headers: res.headers,
                        contentType: res.contentType ?? "application/octet-stream",
                        body: res.body,
                    }
                }

                if (typeof res.body === "string") {
                    return {
                        status,
                        headers: res.headers,
                        contentType: res.contentType ?? "text/plain; charset=utf-8",
                        body: Buffer.from(res.body),
                    }
                }

                return {
                    status,
                    headers: res.headers,
                    contentType: res.contentType ?? "application/json",
                    body: Buffer.from(JSON.stringify(res.body ?? null)),
                }
            }

            return {
                status: 200,
                contentType: "application/json",
                body: Buffer.from(JSON.stringify(result)),
            }
        })
    }

    async get(pattern: string, handler: RouteHandler) {
        await this.on("GET", pattern, handler)
    }

    async post(pattern: string, handler: RouteHandler) {
        await this.on("POST", pattern, handler)
    }

    async put(pattern: string, handler: RouteHandler) {
        await this.on("PUT", pattern, handler)
    }

    async patch(pattern: string, handler: RouteHandler) {
        await this.on("PATCH", pattern, handler)
    }

    async delete(pattern: string, handler: RouteHandler) {
        await this.on("DELETE", pattern, handler)
    }

    async static(urlPrefix: string, folderPath: string) {
        await this.oxide.serveStatic(urlPrefix, folderPath)
    }

    async listen(port: number) {
        await this.oxide.listen(port)
        console.log(`Server listening on http://localhost:${port}`)
    }
}

export type RequestBody = string | Buffer | Uint8Array | Record<string, unknown> | null

export interface ClientRequestOptions {
	method?: string
	headers?: Record<string, string>
	body?: RequestBody
}

export interface TypedResponse<T = unknown> {
	status: number
	ok: boolean
	headers: Record<string, string>
	body: Buffer
	text(): string
	json(): T
}

export class OxideClient {
	private oxideClient: Client
	private baseUrl: string
	private defaultHeaders: Record<string, string>
	
	constructor(options?: { baseUrl?: string; headers?: Record<string, string> }) {
		this.oxideClient = new Client()
		this.baseUrl = options?.baseUrl?.replace(/\/$/, "") ?? ""
		this.defaultHeaders = options?.headers ?? {}
	}
	
	private resolveUrl(path: string): string {
		if (path.startsWith("http://") || path.startsWith("https://")) {
			return path
		}
		const normalizedPath = path.startsWith("/") ? path : `/${path}`
		return `${this.baseUrl}${normalizedPath}`
	}
	
	private serializeBody(
		body: RequestBody | undefined,
		headers: Record<string, string>,
	): Buffer | undefined {
		if (body == null) return undefined
		if (Buffer.isBuffer(body)) return body
		if (body instanceof Uint8Array) return Buffer.from(body)
		if (typeof body === "string") return Buffer.from(body, "utf-8")
		
		// Auto-serialize plain objects to JSON and set Content-Type if missing
		const hasContentType = Object.keys(headers).some(
			(k) => k.toLowerCase() === "content-type",
		)
		if (!hasContentType) {
			headers["content-type"] = "application/json"
		}
		return Buffer.from(JSON.stringify(body), "utf-8")
	}
	
	async fetch<T = unknown>(
		path: string,
		options: ClientRequestOptions = {},
	): Promise<TypedResponse<T>> {
		const headers: Record<string, string> = {
			...this.defaultHeaders,
			...options.headers,
		}
		
		const bodyBuffer = this.serializeBody(options.body, headers)
		
		const res: FetchResponse = await this.oxideClient.fetch(this.resolveUrl(path), {
			method: options.method ?? "GET",
			headers,
			body: bodyBuffer,
		})
		
		return {
			status: res.status,
			ok: res.status >= 200 && res.status < 300,
			headers: res.headers,
			body: res.body,
			text() {
				return res.body.toString("utf-8")
			},
			json<R = T>() {
				return JSON.parse(res.body.toString("utf-8")) as R
			},
		}
	}
	
	get<T = unknown>(path: string, headers?: Record<string, string>): Promise<TypedResponse<T>> {
		return this.fetch<T>(path, { method: "GET", headers })
	}
	
	post<T = unknown>(
		path: string,
		body?: RequestBody,
		headers?: Record<string, string>,
	): Promise<TypedResponse<T>> {
		return this.fetch<T>(path, { method: "POST", body, headers })
	}
	
	put<T = unknown>(
		path: string,
		body?: RequestBody,
		headers?: Record<string, string>,
	): Promise<TypedResponse<T>> {
		return this.fetch<T>(path, { method: "PUT", body, headers })
	}
	
	patch<T = unknown>(
		path: string,
		body?: RequestBody,
		headers?: Record<string, string>,
	): Promise<TypedResponse<T>> {
		return this.fetch<T>(path, { method: "PATCH", body, headers })
	}
	
	delete<T = unknown>(path: string, headers?: Record<string, string>): Promise<TypedResponse<T>> {
		return this.fetch<T>(path, { method: "DELETE", headers })
	}
}
