import type { OxideResponse } from "../index.js";
import type { Context } from "./context.js";

export interface CookieOptions {
	path?: string;
	domain?: string;
	maxAge?: number;
	expires?: Date;
	httpOnly?: boolean;
	secure?: boolean;
	sameSite?: "Strict" | "Lax" | "None";
}

export interface FullResponse {
	status?: number;
	body?: unknown;
	headers?: Record<string, string>;
	contentType?: string;
}

export type RouteResult =
	| string
	| FullResponse
	| OxideResponse
	| Record<string, unknown>
	| unknown[]
	| number
	| boolean
	| null
	| void;

export type RouteHandler<S extends Record<string, any> = Record<string, any>> = (
	ctx: Context<S>,
) => Promise<RouteResult> | RouteResult;

export type Next = () => Promise<OxideResponse>;

export type Middleware<S extends Record<string, any> = Record<string, any>> = (
	ctx: Context<S>,
	next: Next,
) => Promise<RouteResult> | RouteResult;

export type ErrorHandler<S extends Record<string, any> = Record<string, any>> = (
	err: unknown,
	ctx: Context<S>,
) => Promise<RouteResult> | RouteResult;

export interface MountedMiddleware {
	prefix?: string;
	fn: Middleware<any>;
}
