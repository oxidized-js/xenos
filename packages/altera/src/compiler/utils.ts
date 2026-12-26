import {tsPlugin} from "@sveltejs/acorn-typescript"
import {type Options, Parser, type Program} from "acorn"
import MagicString from "magic-string"
import type {JsxNode} from "./types.ts"

class TsAcorn extends Parser {
	constructor(options: Options, input: string, startPos?: number) {
		super(options, input, startPos)
	}
}

const TsParser = tsPlugin({jsx: true})(TsAcorn)

export const parseJsx = (code: string): Program =>
	TsParser.parse(code, {
		sourceType: "module",
		ecmaVersion: "latest",
		locations: true,
	})

export const isComponentTag = (name?: JsxNode | string): boolean => {
	if (!name || typeof name === "string") {
		return false
	}
	if (name.type === "JSXIdentifier" && typeof name.name === "string") {
		const code = name.name.charCodeAt(0)
		return code >= 65 && code <= 90
	}
	return name.type === "JSXMemberExpression"
}

export const isDynamicExpr = (expr?: JsxNode): boolean => {
	if (!expr) {
		return false
	}
	switch (expr.type) {
		case "JSXEmptyExpression":
		case "Literal":
		case "ArrowFunctionExpression":
		case "FunctionExpression":
			return false
		case "TemplateLiteral":
			return (expr.expressions?.length ?? 0) > 0
		case "UnaryExpression":
			return expr.argument?.type !== "Literal"
		default:
			return true
	}
}

export const wrapExpr = (expr: JsxNode | undefined, s: MagicString): void => {
	if (!isDynamicExpr(expr) || !expr) {
		return
	}
	s.prependLeft(expr.start, "() => (")
	s.appendRight(expr.end, ")")
}

const VOID_ELEMENTS = new Set([
	"area", "base", "br", "col", "embed", "hr", "img",
	"input", "link", "meta", "source", "track", "wbr",
])

const NON_HTML_TAGS = new Set([
	"svg", "math", "circle", "defs", "ellipse", "g", "line", "linearGradient",
	"mask", "path", "pattern", "polygon", "polyline", "radialGradient", "rect",
	"stop", "symbol", "text", "tspan", "use", "clipPath", "foreignObject",
])

const escapeAttr = (str: string): string =>
	str.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;")

const escapeText = (str: string): string =>
	str.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")

/**
 * Attempt to serialize a purely static JSXElement subtree into an HTML string
 * for `<template>` `cloneNode(true)` hoisting. Returns `null` if any part is dynamic.
 */
export const trySerializeStaticElement = (node: JsxNode): string | null => {
	const opening = node.openingElement
	if (!opening || isComponentTag(opening.name)) return null
	if (!opening.name || typeof opening.name === "string" || opening.name.type !== "JSXIdentifier") {
		return null
	}

	const tag = opening.name.name as string
	if (NON_HTML_TAGS.has(tag)) return null

	let attrs = ""
	for (const attr of opening.attributes ?? []) {
		if (attr.type !== "JSXAttribute") return null // bail on JSXSpreadAttribute
		if (!attr.name || typeof attr.name === "string" || attr.name.type !== "JSXIdentifier") {
			return null // bail on namespaced directives (use:, class:, style:)
		}

		const rawName = attr.name.name as string
		if (rawName === "ref" || rawName === "key" || rawName.toLowerCase().startsWith("on")) {
			return null
		}

		const attrName = rawName === "className" ? "class" : rawName
		const val = attr.value

		if (val == null) {
			attrs += ` ${attrName}`
			continue
		}

		if (typeof val === "string") {
			attrs += ` ${attrName}="${escapeAttr(val)}"`
			continue
		}

		if (val.type === "Literal") {
			const lit = (val as unknown as { value: unknown }).value
			if (typeof lit === "string" || typeof lit === "number") {
				attrs += ` ${attrName}="${escapeAttr(String(lit))}"`
				continue
			}
			return null
		}

		if (val.type === "JSXExpressionContainer" && val.expression?.type === "Literal") {
			const lit = (val.expression as unknown as { value: unknown }).value
			if (lit === true) {
				attrs += ` ${attrName}`
				continue
			}
			if (lit === false || lit == null) {
				continue
			}
			if (typeof lit === "string" || typeof lit === "number") {
				attrs += ` ${attrName}="${escapeAttr(String(lit))}"`
				continue
			}
		}

		return null
	}

	if (VOID_ELEMENTS.has(tag)) {
		return `<${tag}${attrs}>`
	}

	let innerHtml = ""
	for (const child of node.children ?? []) {
		if (child.type === "JSXText") {
			const raw = (child as unknown as { value: string }).value
			// Collapse JSX formatting newlines/indentation matching standard JSX whitespace rules
			const collapsed = raw.replace(/\r\n?/g, "\n").replace(/\n[ \t]*/g, " ")
			if (collapsed.trim() === "" && raw.includes("\n")) continue
			innerHtml += escapeText(collapsed)
			continue
		}

		if (child.type === "JSXElement") {
			const serializedChild = trySerializeStaticElement(child)
			if (serializedChild === null) return null
			innerHtml += serializedChild
			continue
		}

		if (child.type === "JSXExpressionContainer" && child.expression?.type === "Literal") {
			const lit = (child.expression as unknown as { value: unknown }).value
			if (lit == null || typeof lit === "boolean") continue
			innerHtml += escapeText(String(lit))
			continue
		}

		return null
	}

	return `<${tag}${attrs}>${innerHtml}</${tag}>`
}