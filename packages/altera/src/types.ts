//#region JSX
export interface JSXElement {
	tagName: string
	props: Record<string, unknown>
	children: JSXChild[]
	dom: Node
}

export interface JSXChildAccessor {
	(): JSXChild
}

/** Values accepted as JSX children, including accessors for reactive output. */
export type JSXChild =
	| Node
	| JSXElement
	| string
	| number
	| boolean
	| null
	| undefined
	| JSXChildAccessor
	| JSXChild[]

/** For components that accept optional children (layouts, cards, buttons, providers). */
export type ParentProps<P = {}> = P & {
	children?: JSXChild
}

/** Helper type for components typed with ParentProps. */
export type ParentComponent<P = {}> = (props: ParentProps<P>) => JSXElement

/** For components that must not accept children (inputs, icons, void elements). */
export type VoidProps<P = {}> = P & {
	children?: never
}

/** Props shape for components that receive children or render functions. */
export type FlowProps<P = {}, C = JSXChild> = P & {
	children: C
}

export type FlowComponent<P = {}, C = JSXChild> = (props: FlowProps<P, C>) => JSXElement

export type EventHandler<E extends Event = Event> =
	| ((event: E) => unknown)
	| {}
	| null
	| undefined
	| boolean

export type EventHandlers = {
	[K in keyof HTMLElementEventMap as `on${Capitalize<K>}` | `on${K}`]?: EventHandler<HTMLElementEventMap[K]>
} & {
	[key: `on${string}`]: EventHandler<Event>
}

export type StyleObject = Partial<CSSStyleDeclaration> & Record<`--${string}`, string | number | undefined>

export interface CustomLayoutOverrides<TElement extends Element = HTMLElement> {
	class?: string | Accessor<string>
	className?: string | Accessor<string>
	style?: string | StyleObject | Accessor<string | StyleObject>
	ref?: (el: TElement) => void
	children?: JSXChild
	key?: string | number

	[key: `use:${string}`]: unknown

	[key: `class:${string}`]: boolean | Accessor<boolean> | undefined

	[key: `style:${string}`]: string | number | boolean | null | undefined | Accessor<string | number | boolean | null | undefined>

	[key: `data-${string}`]: unknown

	[key: `aria-${string}`]: unknown
}

export type ReactiveAttributes<T> = {
	[K in keyof T]?: T[K] | Accessor<T[K]>
}

export type ReactiveProps<K extends keyof HTMLElementTagNameMap> = ReactiveAttributes<
	Omit<Partial<HTMLElementTagNameMap[K]>, keyof CustomLayoutOverrides | keyof EventHandlers | "children">
> &
	CustomLayoutOverrides<HTMLElementTagNameMap[K]> &
	EventHandlers

export type JSXComponent<P = Record<string, unknown>> = (props: P) => JSXElement

/** Internal description of one conditional branch collected by `Switch`. */
export interface MatchDescriptor<T = unknown> {
	readonly __jsxrMatch: true
	when: T | undefined | null | false | Accessor<T | undefined | null | false>
	children?: JSXChild | ((item: NonNullable<T>) => JSXChild)
}

//#endregion

//#region Signals
export type Listener = (() => void) & { deps?: Set<Set<Listener>> }

/** Setter callback that mutates a store through its tracked proxy. */
export type StoreSetter<T> = (recipe: (draft: T) => void) => void

/** Read a reactive value and subscribe the current computation to it. */
export type Accessor<T> = () => T

/** Write a value or derive the next value from the current one. */
export type Setter<T> = (next: T | ((prev: T) => T)) => T

/** Reactive scope that owns cleanup callbacks and context values. */
export interface Owner {
	parent: Owner | null
	cleanups: Array<() => void>
	contexts: Map<symbol, unknown>
	name?: string
	children: Set<Owner>
	signals: { name?: string; read: () => unknown; subscribers: Set<Listener> }[]
}

/** Identity and fallback value shared by a context and its provider. */
export interface BaseContext<T> {
	readonly id: symbol
	readonly defaultValue: T
}

/** Readable async value with reactive status accessors. */
export interface Resource<T> {
	(): T | undefined

	/** True while the initial request or a refetch is running. */
	loading: Accessor<boolean>
	/** Most recent fetch error. */
	error: Accessor<unknown>
	/** Current unresolved, pending, ready, refreshing, or error state. */
	state: Accessor<ResourceState>
}

/** Imperative operations paired with a resource accessor. */
export interface ResourceActions<T> {
	mutate: Setter<T | undefined>
	refetch: () => Promise<T | undefined>
}

export type ResourceState = "unresolved" | "pending" | "ready" | "refreshing" | "error"
//#endregion

//#region Directives
export type ActionReturn<TParam = unknown> = {
	update?: (param: TParam) => void
	destroy?: () => void
} | void


/**
 * Any plain function with signature (el: HTMLElement, param: T) => { update?: (next: T) => void; destroy?: () => void } | void
 * automatically works as use:<fnName>={...} with zero compiler changes and zero registration
 * @example
 * ```ts
 * import type { Action } from "@synergy-js/altera"
 *
 * // 1. Click-outside directive
 * const clickOutside: Action<HTMLElement, () => void> = (el, handler) => {
 * 	let currentHandler = handler
 * 	const onPointerDown = (e: PointerEvent) => {
 * 		if (!el.contains(e.target as Node)) currentHandler()
 * 	}
 * 	document.addEventListener("pointerdown", onPointerDown)
 * 	return {
 * 		update: (next) => { currentHandler = next },
 * 		destroy: () => document.removeEventListener("pointerdown", onPointerDown),
 * 	}
 * }
 *
 * // 2. Auto-focus directive (no param needed!)
 * const autofocus: Action<HTMLInputElement, undefined> = (el) => {
 * 	queueMicrotask(() => el.focus())
 * }
 *
 * // 3. ResizeObserver directive
 * const resize: Action<HTMLElement, (rect: DOMRectReadOnly) => void> = (el, cb) => {
 * 	const ro = new ResizeObserver(([entry]) => entry && cb(entry.contentRect))
 * 	ro.observe(el)
 * 	return {
 * 		destroy: () => ro.disconnect(),
 * 	}
 * }
 *
 * // Used directly on ANY element:
 * <div use:clickOutside={() => setOpen(false)}>
 * 	<input use:autofocus />
 * 	<section use:resize={(rect) => setWidth(rect.width)} />
 * </div>
 *
 * ```
 * */
export type Action<TElement extends Element = HTMLElement, TParam = undefined> = (
	node: TElement,
	param: TParam,
) => ActionReturn<TParam>
//#endregion

