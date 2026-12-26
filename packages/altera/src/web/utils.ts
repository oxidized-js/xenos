import {createEffect, runWithOwner} from "../signals"
import type {JSXChild, JSXElement} from "../types.ts"

// ---------------------------------------------------------------------------
// Scratch Buffers (Zero-Allocation Child Normalization)
// ---------------------------------------------------------------------------
const STACK_BUF: unknown[] = new Array(256)
const NODE_BUF: Node[] = new Array(256)

const normalizeToNodes = (root: unknown): number => {
	let sp = 0
	let count = 0
	STACK_BUF[sp++] = root

	while (sp > 0) {
		let value = STACK_BUF[--sp]
		STACK_BUF[sp] = undefined

		while (typeof value === "function") {
			value = (value as () => unknown)()
		}

		if (value == null || typeof value === "boolean") {
			continue
		}

		if (Array.isArray(value)) {
			for (let i = value.length - 1; i >= 0; i--) {
				STACK_BUF[sp++] = value[i]
			}
			continue
		}

		if (value instanceof DocumentFragment) {
			for (let node = value.firstChild; node !== null; node = node.nextSibling) {
				NODE_BUF[count++] = node
			}
			continue
		}

		if (value instanceof Node) {
			NODE_BUF[count++] = value
			continue
		}

		if (typeof value === "object" && "dom" in value) {
			STACK_BUF[sp++] = (value as JSXElement).dom
			continue
		}

		NODE_BUF[count++] = document.createTextNode(String(value))
	}

	return count
}

// ---------------------------------------------------------------------------
// DOM Attributes & Styles
// ---------------------------------------------------------------------------

const prevStyles = new WeakMap<HTMLElement, Record<string, string>>()
const kebabCache = new Map<string, string>()

const toKebab = (key: string): string => {
	let cached = kebabCache.get(key)
	if (cached === undefined) {
		cached = key.replace(/[A-Z]/g, (m) => `-${m.toLowerCase()}`)
		kebabCache.set(key, cached)
	}
	return cached
}

const applyStyle = (el: HTMLElement, next: Record<string, unknown>): void => {
	const prev = prevStyles.get(el)
	const snapshot: Record<string, string> = {}

	if (prev) {
		for (const key in prev) {
			if (!(key in next)) el.style.removeProperty(toKebab(key))
		}
	}

	for (const key in next) {
		const raw = next[key]
		const val = raw == null ? "" : String(raw)
		snapshot[key] = val

		if (!prev || prev[key] !== val) {
			el.style.setProperty(toKebab(key), val)
		}
	}

	prevStyles.set(el, snapshot)
}

const isStringBooleanAttr = (name: string): boolean => {
	if (name.length < 5 || name.charCodeAt(4) !== 45) {
		return false
	}

	const c0 = name.charCodeAt(0)
	return (c0 === 97 && name.startsWith("aria-")) || (c0 === 100 && name.startsWith("data-"))
}

/** Apply a normalized JSX prop value to a DOM element. */
export const applyAttribute = (el: HTMLElement, name: string, value: unknown): void => {
	if (name === "style" && typeof value === "object" && value !== null) {
		applyStyle(el, value as Record<string, unknown>)
		return
	}

	if (name === "value" && "value" in el) {
		const next = value == null ? "" : String(value)
		if ((el as HTMLInputElement).value !== next) {
			(el as HTMLInputElement).value = next
		}
		return
	}

	if (name === "checked" && "checked" in el) {
		(el as HTMLInputElement).checked = Boolean(value)
		return
	}

	if (name === "disabled" && "disabled" in el) {
		(el as HTMLButtonElement).disabled = Boolean(value)
		return
	}


	if (value == null || (value === false && !isStringBooleanAttr(name))) {
		el.removeAttribute(name)
	} else if (value === true) {
		el.setAttribute(name, isStringBooleanAttr(name) ? "true" : "")
	} else if (typeof value !== "object") {
		el.setAttribute(name, String(value))
	}
}

// ---------------------------------------------------------------------------
// DOM Children & Fragments
// ---------------------------------------------------------------------------

const bindReactiveChild = (parent: Node, getter: () => unknown): void => {
	const marker = document.createComment("")
	parent.appendChild(marker)

	let currentNodes: Node[] = []

	createEffect(() => {
		const count = normalizeToNodes(getter())

		// Fast path: single text node update in place (no DOM removal/insertion)
		if (
			currentNodes.length === 1 &&
			count === 1 &&
			currentNodes[0].nodeType === Node.TEXT_NODE &&
			NODE_BUF[0].nodeType === Node.TEXT_NODE
		) {
			if (currentNodes[0].nodeValue !== NODE_BUF[0].nodeValue) {
				currentNodes[0].nodeValue = NODE_BUF[0].nodeValue
			}
			NODE_BUF[0] = undefined!
			return
		}

		for (let i = 0; i < currentNodes.length; i++) {
			currentNodes[i].parentNode?.removeChild(currentNodes[i])
		}

		const host = marker.parentNode
		const nextNodes: Node[] = new Array(count)
		let ref: Node = marker

		for (let i = 0; i < count; i++) {
			const next = NODE_BUF[i]
			NODE_BUF[i] = undefined!
			nextNodes[i] = next

			if (host) {
				host.insertBefore(next, ref.nextSibling)
				ref = next
			}
		}

		currentNodes = nextNodes
	}, {name: "dom:text"})
}

/** Append children, wiring function children to reactive DOM updates. */
export const appendDomChildren = (parent: Node, child: JSXChild): void => {
	const stack: JSXChild[] = [child]

	while (stack.length > 0) {
		const current = stack.pop()

		if (Array.isArray(current)) {
			for (let i = current.length - 1; i >= 0; i--) {
				stack.push(current[i])
			}
			continue
		}

		if (current == null || typeof current === "boolean") {
			continue
		}

		if (current instanceof Node) {
			parent.appendChild(current)
		} else if (typeof current === "object" && "dom" in current) {
			parent.appendChild(current.dom)
		} else if (typeof current === "function") {
			bindReactiveChild(parent, current as () => unknown)
		} else {
			parent.appendChild(document.createTextNode(String(current)))
		}
	}
}

/** Wrap children in a fragment-like JSX element without adding a DOM wrapper. */
export const renderFragment = (rawChildren: JSXChild): JSXElement => {
	const children: JSXChild[] = rawChildren == null ? [] : Array.isArray(rawChildren) ? rawChildren : [rawChildren]

	if (typeof document === "undefined") {
		return {tagName: "", props: {}, children, dom: null!}
	}

	const frag = document.createDocumentFragment()
	appendDomChildren(frag, children)

	return {tagName: "", props: {}, children, dom: frag}
}

// ---------------------------------------------------------------------------
// SSR / HTML String Serialization
// ---------------------------------------------------------------------------

const VOID_TAGS = new Set([
	"area", "base", "br", "col", "embed", "hr", "img",
	"input", "link", "meta", "source", "track", "wbr",
])

const ESCAPE_RE = /[&<>"']/g
const ESCAPE_MAP: Record<string, string> = {
	"&": "&amp;",
	"<": "&lt;",
	">": "&gt;",
	"\"": "&quot;",
	"'": "&#39;",
}

const escapeHtml = (str: string): string => str.replace(ESCAPE_RE, (ch) => ESCAPE_MAP[ch]!)

const serializeStyleObject = (styleObj: Record<string, unknown>): string => {
	let out = ""
	for (const key in styleObj) {
		const val = styleObj[key]
		if (val == null || val === "") {
			continue
		}
		out += `${toKebab(key)}:${String(val)};`
	}
	return out
}

const serializeNode = (root: JSXChild): string => {
	const stack: (JSXChild | { __closingTag: string })[] = [root]
	let html = ""

	while (stack.length > 0) {
		let node = stack.pop()

		if (typeof node === "object" && node !== null && "__closingTag" in node) {
			html += `</${node.__closingTag}>`
			continue
		}

		while (typeof node === "function") {
			node = (node as () => JSXChild)()
		}

		if (node == null || typeof node === "boolean") {
			continue
		}

		if (Array.isArray(node)) {
			for (let i = node.length - 1; i >= 0; i--) {
				stack.push(node[i])
			}
			continue
		}

		if (typeof node !== "object" || !("tagName" in node)) {
			html += escapeHtml(String(node))
			continue
		}
		
		if ("rawHtml" in node && typeof (node as { rawHtml?: string }).rawHtml === "string") {
			html += (node as { rawHtml: string }).rawHtml
			continue
		}

		const {tagName, props, children} = node
		if (!tagName) {
			for (let i = children.length - 1; i >= 0; i--) {
				stack.push(children[i])
			}
			continue
		}

		let attrs = ""
		for (const k in props) {
			const rawVal = props[k]
			const val = typeof rawVal === "function" ? (rawVal as () => unknown)() : rawVal
			if (val == null || val === false) {
				continue
			}

			if (k === "style" && typeof val === "object") {
				const serialized = serializeStyleObject(val as Record<string, unknown>)
				if (serialized) {
					attrs += ` style="${escapeHtml(serialized)}"`
				}
				continue
			}

			if (typeof val === "object") {
				continue
			}
			attrs += val === true ? ` ${k}` : ` ${k}="${escapeHtml(String(val))}"`
		}

		html += `<${tagName}${attrs}>`
		if (VOID_TAGS.has(tagName)) {
			continue
		}

		stack.push({__closingTag: tagName})
		for (let i = children.length - 1; i >= 0; i--) {
			stack.push(children[i])
		}
	}

	return html
}

/** Serialize JSX to HTML synchronously without mounting it into the document. */
export const renderToString = (app: unknown): string => {
	const owned = runWithOwner(() => (typeof app === "function" ? (app as () => JSXChild)() : (app as JSXChild)))
	try {
		return serializeNode(owned.result)
	} finally {
		owned.dispose()
	}
}


/** Create a cached DOM template cloner for static JSX subtrees. */
export const template = (html: string): (() => JSXElement) => {
	let cached: Node | null = null
	return (): JSXElement => {
		if (typeof document === "undefined") {
			return {tagName: "", rawHtml: html, props: {}, children: [], dom: null!} as JSXElement
		}
		if (cached === null) {
			const t = document.createElement("template")
			t.innerHTML = html
			cached = t.content.firstChild!
		}
		return {
			tagName: "",
			props: {},
			children: [],
			dom: cached.cloneNode(true),
		}
	}
}
