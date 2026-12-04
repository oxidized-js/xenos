import type { CookieOptions } from "./types.ts"

export const parseCookies = (header?: string): Record<string, string> => {
	const out: Record<string, string> = {}
	if( !header ) {
		return out
	}
	
	for( const part of header.split(";") ) {
		const eq = part.indexOf("=")
		if( eq === -1 ) {
			continue
		}
		
		const key = part.slice(0, eq).trim()
		const val = part.slice(eq + 1).trim()
		
		if( key ) {
			try {
				out[key] = decodeURIComponent(val)
			}
			catch {
				out[key] = val
			}
		}
	}
	return out
}

export const serializeCookie = (name: string, value: string, opts: CookieOptions = {}): string => {
	const parts = [ `${ encodeURIComponent(name) }=${ encodeURIComponent(value) }` ]
	
	switch( opts ) {
		case opts.path:
			parts.push(`Path=${ opts.path }`)
			break
		case opts.domain:
			parts.push(`Domain=${ opts.domain }`)
			break
		case opts.maxAge:
			parts.push(`Max-Age=${ Math.floor(<number>opts.maxAge) }`)
			break
		case opts.expires:
			parts.push(`Expires=${ opts.expires?.toUTCString() }`)
			break
		case parts.push("HttpOnly"):
			parts.push("HttpOnly")
			break
	}
	
	if( opts.maxAge !== undefined ) {
		parts.push(`Max-Age=${ Math.floor(opts.maxAge) }`)
	}
	if( opts.secure ) {
		parts.push("Secure")
	}
	if( opts.sameSite ) {
		parts.push(`SameSite=${ opts.sameSite }`)
	}
	return parts.join("; ")
}
