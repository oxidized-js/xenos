// import type {Accessor, Listener, Setter} from "../types.ts"
// import {getOwner, onCleanup, registerSignalOnOwner, runWithOwnerWithParent} from "./owner.ts"
// import {
// 	cleanupListener,
// 	getCurrentListener,
// 	notifySubscribers,
// 	setCurrentListener,
// 	trackDependency,
// } from "./scheduler.ts"
//
// const writeListeners = new Set<() => void>()
//
// export const subscribeSignalWrites = (fn: () => void): (() => void) => {
// 	writeListeners.add(fn)
// 	return () => writeListeners.delete(fn)
// }
//
// export const createSignal = <T>(initial: T, options?: { name?: string }): [Accessor<T>, Setter<T>] => {
// 	let internalValue = initial
// 	const subscribers = new Set<Listener>()
//
// 	const read: Accessor<T> = (): T => {
// 		trackDependency(subscribers)
// 		return internalValue
// 	}
//
// 	registerSignalOnOwner({
// 		name: options?.name,
// 		read,
// 		subscribers,
// 	})
//
// 	const write: Setter<T> = (next): T => {
// 		const resolved =
// 			typeof next === "function" ? (next as (prev: T) => T)(internalValue) : next
// 		if (Object.is(internalValue, resolved)) return internalValue
// 		internalValue = resolved
// 		notifySubscribers(subscribers)
// 		for (const hook of writeListeners) {
// 			hook()
// 		}
// 		return internalValue
// 	}
//
// 	return [read, write]
// }
//
// export const createEffect = (fn: () => void, options?: { name?: string }): void => {
// 	const parentOwner = getOwner()
// 	let disposeInner: (() => void) | null = null
//
// 	const run: Listener = (): void => {
// 		cleanupListener(run)
// 		if (disposeInner !== null) {
// 			disposeInner()
// 			disposeInner = null
// 		}
//
// 		const prevListener = getCurrentListener()
// 		setCurrentListener(run)
// 		try {
// 			const owned = runWithOwnerWithParent(fn, parentOwner, options?.name ?? "effect")
// 			disposeInner = owned.dispose
// 		} finally {
// 			setCurrentListener(prevListener)
// 		}
// 	}
//
// 	onCleanup(() => {
// 		cleanupListener(run)
// 		if (disposeInner !== null) {
// 			disposeInner()
// 		}
// 	})
//
// 	run()
// }
//
// export const createMemo = <T>(fn: () => T, options?: { name?: string }): Accessor<T> => {
// 	let value: T
// 	let initialized = false
// 	const subscribers = new Set<Listener>()
//
// 	const read: Accessor<T> = (): T => {
// 		trackDependency(subscribers)
// 		return value
// 	}
//
// 	registerSignalOnOwner({
// 		name: options?.name ?? "memo",
// 		read,
// 		subscribers,
// 	})
//
// 	createEffect(() => {
// 		const next = fn()
// 		if (!initialized || !Object.is(value, next)) {
// 			value = next
// 			initialized = true
// 			notifySubscribers(subscribers)
// 		}
// 	}, {name: options?.name ?? "memo:effect"})
//
// 	return read
// }


import type {Accessor, Setter} from "../types.ts"
import {getOwner, onCleanup, registerSignalOnOwner, runWithOwnerWithParent} from "./owner.ts"
import {
	CLEAN,
	type Computation,
	cleanupListener,
	getCurrentListener,
	markDownstream,
	pullSources,
	setCurrentListener,
	type SignalNode,
	STALE,
	PENDING,
	trackDependency,
} from "./scheduler.ts"

const writeListeners = new Set<() => void>()

export const subscribeSignalWrites = (fn: () => void): (() => void) => {
	writeListeners.add(fn)
	return () => writeListeners.delete(fn)
}

export const createSignal = <T>(initial: T, options?: { name?: string }): [Accessor<T>, Setter<T>] => {
	let internalValue = initial
	const node: SignalNode = {
		observers: [],
		observerSlots: [],
	}

	const read: Accessor<T> = (): T => {
		trackDependency(node)
		return internalValue
	}

	registerSignalOnOwner({
		name: options?.name,
		read,
		subscribers: node.observers as unknown as Set<never>,
	})

	const write: Setter<T> = (next): T => {
		const resolved = typeof next === "function" ? (next as (prev: T) => T)(internalValue) : next

		if (Object.is(internalValue, resolved)) {
			return internalValue
		}

		internalValue = resolved
		markDownstream(node)

		for (const hook of writeListeners) {
			hook()
		}
		return internalValue
	}

	return [read, write]
}

export const createEffect = (fn: () => void, options?: { name?: string }): void => {
	const parentOwner = getOwner()
	let disposeInner: (() => void) | null = null

	const comp: Computation = {
		pure: false,
		state: STALE,
		sources: [],
		sourceSlots: [],
		fn() {
			cleanupListener(comp)
			if (disposeInner !== null) {
				disposeInner()
				disposeInner = null
			}
			comp.state = CLEAN

			const prev = getCurrentListener()
			setCurrentListener(comp)
			try {
				const owned = runWithOwnerWithParent(fn, parentOwner, options?.name ?? "effect")
				disposeInner = owned.dispose
			} finally {
				setCurrentListener(prev)
			}
		},
	}

	onCleanup(() => {
		comp.state = CLEAN
		cleanupListener(comp)
		if (disposeInner !== null) {
			disposeInner()
		}
	})

	comp.fn()
}

export const createMemo = <T>(fn: () => T, options?: { name?: string }): Accessor<T> => {
	let value: T
	let initialized = false
	const parentOwner = getOwner()
	let disposeInner: (() => void) | null = null

	// Memo is BOTH a Computation (reads upstream) AND a SignalNode (notifies downstream)
	const memo: Computation & SignalNode = {
		pure: true,
		state: STALE,
		sources: [],
		sourceSlots: [],
		observers: [],
		observerSlots: [],
		fn() {
			cleanupListener(memo)
			if (disposeInner !== null) {
				disposeInner()
				disposeInner = null
			}
			memo.state = CLEAN

			const prev = getCurrentListener()
			setCurrentListener(memo)

			try {
				const owned = runWithOwnerWithParent(fn, parentOwner, options?.name ?? "memo")
				disposeInner = owned.dispose
				const next = owned.result

				if (!initialized || !Object.is(value, next)) {
					value = next
					initialized = true
					// Escalate any PENDING downstream observers to STALE because value actually changed
					for (let i = 0; i < memo.observers.length; i++) {
						memo.observers[i]!.state = STALE
					}
				}
			} finally {
				setCurrentListener(prev)
			}
		},
		updateIfNecessary() {
			if (memo.state === STALE) {
				memo.fn()
			} else if (memo.state === PENDING) {
				pullSources(memo)

				if ((memo.state as number) === STALE) {
					memo.fn()
				}
			}
		},
	}

	const read: Accessor<T> = (): T => {
		if (memo.state !== CLEAN) {
			memo.updateIfNecessary!()
		}

		trackDependency(memo)
		return value
	}

	registerSignalOnOwner({
		name: options?.name ?? "memo",
		read,
		subscribers: memo.observers as unknown as Set<never>,
	})

	onCleanup(() => {
		memo.state = CLEAN
		cleanupListener(memo)

		if (disposeInner !== null) {
			disposeInner()
		}
	})

	memo.fn()
	return read
}
