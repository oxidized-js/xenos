import {createEffect, onCleanup, runWithOwner, untrack} from "../signals"
import type {Accessor, Action, JSXChild, JSXComponent, JSXElement, ReactiveProps} from "../types.ts"
import {appendDomChildren, applyAttribute, renderFragment} from "./utils.js"

export const Fragment: symbol = Symbol.for("altera.dom.fragment")


/**
 * Because the compiler turns style:color={val} into an internal prop named __styleList,
 * both loops need to skip "__styleList" alongside "children", "ref", "key", "__use", and "__classList"
 * so it doesn't leak into elementProps as a bogus attribute
 * */
const isReservedProp = (k: string): boolean =>
	k === "children" ||
	k === "ref" ||
	k === "key" ||
	k === "__use" ||
	k === "__classList" ||
	k === "__styleList"

/** Mount an app into a DOM target and return a disposer that unmounts and cleans it up. */
export const mount = (app: JSXElement | (() => JSXElement), target: string | Element = "#root"): () => void => {
	const container = typeof target === "string" ? document.querySelector(target) : target

	if (!container) {
		throw new Error(`Mount target not found: ${String(target)}`)
	}

	container.replaceChildren()

	const owned = runWithOwner(() => (typeof app === "function" ? app() : app), undefined, "Root")

	container.appendChild(owned.result.dom)

	return () => {
		owned.dispose()
		container.replaceChildren()
	}
}

/**
 * JSX runtime entry point. Components execute once during setup; function-valued
 * intrinsic props and children are tracked reactively by the DOM runtime.
 */
export const jsx = <TTag extends keyof HTMLElementTagNameMap, TProps extends Record<string, unknown> = ReactiveProps<TTag>>(
	tag: TTag | JSXComponent<TProps & { children?: JSXChild }> | typeof Fragment,
	props: TProps & { children?: JSXChild },
	key?: string | number,
): JSXElement => {
	if (tag === Fragment) {
		return renderFragment(props.children)
	}

	if (typeof tag === "function") {
		const componentProps: Record<string, unknown> = {}

		const getters = props["__getters"] as Record<string, () => unknown> | undefined

		const childrenThunk = "__children" in props ? (props["__children"] as () => JSXChild) : undefined

		for (const k in props) {
			if (k === "__getters" || k === "__children") {
				continue
			}
			componentProps[k] = props[k]
		}

		if (getters) {
			for (const k in getters) {
				Object.defineProperty(componentProps, k, {
					enumerable: true,
					configurable: true,
					get: getters[k],
				})
			}
		}

		if (childrenThunk !== undefined) {
			Object.defineProperty(componentProps, "children", {
				enumerable: true,
				configurable: true,
				get: childrenThunk,
			})
		}

		const owned = runWithOwner(
			() => untrack(() => tag(componentProps as TProps & { children?: JSXChild })),
			undefined,
			tag.name || "Component",
		)
		onCleanup(owned.dispose)
		return owned.result
	}

	const rawChildren = props.children
	const children: JSXChild[] = rawChildren == null ? [] : Array.isArray(rawChildren) ? rawChildren : [rawChildren]

	// SSR / Server branch (no DOM available)
	if (typeof document === "undefined") {
		const elementProps: Record<string, unknown> = {}
		for (const k in props) {
			if (isReservedProp(k)) {
				continue
			}
			
			const raw = props[k]
			const v = typeof raw === "function" ? (raw as () => unknown)() : raw
			if (v == null || v === false || k.toLowerCase().startsWith("on")) {
				continue
			}

			elementProps[k === "className" ? "class" : k] = v
		}
		return {
			tagName: tag.toString(),
			props: elementProps,
			children,
			dom: null!,
		}
	}

	const el = document.createElement(tag.toString())
	const elementProps: Record<string, unknown> = {}

	if (key !== undefined) {
		elementProps["key"] = key
	}

	for (const k in props) {
		if (isReservedProp(k)) {
			continue
		}

		const v = props[k]

		if (v == null || v === false) {
			continue
		}

		const attrName = k === "className" ? "class" : k
		const lowerKey = attrName.toLowerCase()

		if (lowerKey.startsWith("on") && typeof v === "function") {
			el.addEventListener(lowerKey.slice(2), v as EventListener)
			continue
		}

		elementProps[attrName] = v

		if (typeof v === "function") {
			createEffect(() => applyAttribute(el, attrName, (v as () => unknown)()), {name: `dom:attr(${attrName})`})
		} else {
			applyAttribute(el, attrName, v)
		}
	}


	appendDomChildren(el, children)

	const classList = props["__classList"] as Record<string, boolean | (() => boolean)> | undefined
	if (classList) {
		for (const cls in classList) {
			const cond = classList[cls]
			if (typeof cond === "function") {
				createEffect(() => {
					el.classList.toggle(cls, Boolean(cond()))
				}, {name: `dom:class(${cls})`})
			} else if (cond) {
				el.classList.add(cls)
			}
		}
	}

	const styleList = props["__styleList"] as Record<string, unknown> | undefined
	if (styleList) {
		for (const prop in styleList) {
			const val = styleList[prop]
			const cssProp = prop.startsWith("--") ? prop : prop.replace(/[A-Z]/g, (m) => `-${m.toLowerCase()}`)

			if (typeof val === "function") {
				createEffect(() => {
					const resolved = (val as () => unknown)()
					if (resolved == null || resolved === false) {
						el.style.removeProperty(cssProp)
					} else {
						el.style.setProperty(cssProp, String(resolved))
					}
				}, {name: `dom:style(${prop})`})
			} else if (val != null && val !== false) {
				el.style.setProperty(cssProp, String(val))
			}
		}
	}

	const refCallback = props["ref"] as ((el: HTMLElement) => void) | undefined
	if (typeof refCallback === "function") {
		refCallback(el)
	}

	const directives = props["__use"] as Array<[Action<HTMLElement, unknown>, (() => unknown) | undefined]> | undefined
	if (directives) {
		for (let i = 0; i < directives.length; i++) {
			const [action, getParam] = directives[i]
			let isFirstRun = true
			let lifecycle: { update?: (nextParam: unknown) => void; destroy?: () => void } | void

			if (getParam) {
				createEffect(() => {
					const param = getParam()
					if (isFirstRun) {
						isFirstRun = false
						lifecycle = untrack(() => action(el, param))
					} else {
						lifecycle?.update?.(param)
					}
				}, {name: `dom:use(${action.name || "action"})`})
			} else {
				lifecycle = untrack(() => action(el, undefined))
			}

			onCleanup(() => {
				lifecycle?.destroy?.()
			})
		}
	}

	return {
		tagName: tag.toString(),
		props: elementProps,
		children,
		dom: el,
	}
}

export const jsxs: <TTag extends keyof HTMLElementTagNameMap, TProps extends Record<string, unknown> = ReactiveProps<TTag>>(
	tag: TTag | JSXComponent<TProps & { children?: JSXChild }> | typeof Fragment,
	props: TProps & { children?: JSXChild },
	key?: string | number,
) => JSXElement = jsx

export const jsxDEV: <TTag extends keyof HTMLElementTagNameMap, TProps extends Record<string, unknown> = ReactiveProps<TTag>>(
	tag: TTag | JSXComponent<TProps & { children?: JSXChild }> | typeof Fragment,
	props: TProps & { children?: JSXChild },
	key?: string | number,
) => JSXElement = jsx

export namespace JSX {
	export type Element = JSXElement

	export interface ElementChildrenAttribute {
		children: {}
	}

	export interface ElementAttributesProperty {
		props: {}
	}
//@ts-ignore SHUT UP ASSHOLE!
	export type IntrinsicElements = {
		[TTag in keyof HTMLElementTagNameMap]: ReactiveProps<TTag> & {
		[key: `use:${string}`]: unknown
		[key: `class:${string}`]: boolean | (() => boolean) | undefined
		[key: `style:${string}`]: unknown
	}
	}
	//@ts-ignore SHUT UP ASSHOLE!
	type StyleDirectives = {
		[K in keyof CSSStyleDeclaration as CSSStyleDeclaration[K] extends string
			? `style:${K & string}`
			: never]?: string | number | null | undefined | Accessor<string | number | null | undefined>
	} & {
		[key: `style:--${string}`]: string | number | null | undefined | Accessor<string | number | null | undefined>
	}
}