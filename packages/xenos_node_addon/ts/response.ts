import type { XenosResponse } from "../index.js"
import type { FullResponse, RouteResult } from "./types.ts"

const _toHeaderTuples = (headers?: Record<string, string>): Array<[string, string]> | undefined =>
	headers ? Object.entries(headers) : undefined

export const toXenosResponse = (result: RouteResult, defaultStatus = 200): XenosResponse => {
	if(
		result &&
		typeof result === "object" &&
		"status" in result &&
		"body" in result &&
		Buffer.isBuffer((result as XenosResponse).body) &&
		typeof (result as XenosResponse).status === "number"
	) {
		const response = result as XenosResponse
		const headers = response.headers
		// Distinguish an already-normalized `XenosResponse` (tuple headers or
		// an explicit content type) from a `FullResponse` whose `headers` are
		// a plain object and still need converting.
		if(
			Array.isArray(headers) ||
			(headers === undefined && typeof response.contentType === "string")
		) {
			return response
		}
	}
	
	if( typeof result === "string" ) {
		return {
			status: defaultStatus,
			contentType: "text/plain; charset=utf-8",
			body: Buffer.from(result),
		}
	}
	
	if(
		result &&
		typeof result === "object" &&
		("status" in result || "body" in result || "headers" in result)
	) {
		const res = result as FullResponse
		const status = res.status ?? defaultStatus
		
		if( Buffer.isBuffer(res.body) ) {
			return {
				status,
				headers: _toHeaderTuples(res.headers),
				contentType: res.contentType ?? "application/octet-stream",
				body: res.body,
			}
		}
		
		if( typeof res.body === "string" ) {
			return {
				status,
				headers: _toHeaderTuples(res.headers),
				contentType: res.contentType ?? "text/plain; charset=utf-8",
				body: Buffer.from(res.body),
			}
		}
		
		return {
			status,
			headers: _toHeaderTuples(res.headers),
			contentType: res.contentType ?? "application/json",
			body: Buffer.from(JSON.stringify(res.body ?? null)),
		}
	}
	
	return {
		status: defaultStatus,
		contentType: "application/json",
		body: Buffer.from(JSON.stringify(result ?? null)),
	}
}
