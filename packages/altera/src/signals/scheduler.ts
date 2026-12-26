/**
 * 1. Zero Set allocations: Each SignalNode stores flat arrays (observers: Computation[], observerSlots: number[]) and each Computation stores (sources: SignalNode[], sourceSlots: number[]). Removing a dependency on re-run is an O(1) swap-and-pop with zero Set hashing or heap allocations.
 * 2. Two-phase Push-Pull (STALE / PENDING flags + Updates vs. Effects queues):
 * 	• Writing to a signal marks direct memos STALE and downstream memos PENDING, queuing memos into updates and side effects into effects.
 * 	• updates (all createMemo nodes) always settle before effects (createEffect / DOM updates) run—so diamond dependency graphs (A -> B, C -> D) never glitch or run D twice, even without batch().
 * */


export const CLEAN = 0
export const PENDING = 1
export const STALE = 2

export interface SignalNode {
	observers: Computation[]
	observerSlots: number[]
}

export interface Computation {
	fn: () => void
	state: number
	pure: boolean
	sources: SignalNode[]
	sourceSlots: number[]
	updateIfNecessary?: () => void
}

let currentObserver: Computation | null = null
let batchDepth = 0
let flushing = false
const updates: Computation[] = []
const effects: Computation[] = []

export const getCurrentListener = (): Computation | null => currentObserver

export const setCurrentListener = (observer: Computation | null): void => {
	currentObserver = observer
}

/** O(1) bidirectional array link between a signal and the active computation. */
export const trackDependency = (signal: SignalNode): void => {
	if (currentObserver === null) {
		return
	}

	// Avoid duplicate subscription if the same signal is read twice in one pass
	const len = signal.observers.length
	if (len > 0 && signal.observers[len - 1] === currentObserver) {
		return
	}

	const sSlot = signal.observers.length
	const oSlot = currentObserver.sources.length

	signal.observers.push(currentObserver)
	signal.observerSlots.push(oSlot)

	currentObserver.sources.push(signal)
	currentObserver.sourceSlots.push(sSlot)
}

/** O(1) swap-and-pop removal of all tracked dependencies for a computation. */
export const cleanupListener = (comp: Computation): void => {
	const {sources, sourceSlots} = comp

	while (sources.length > 0) {
		const source = sources.pop()!
		const slot = sourceSlots.pop()!
		const lastObs = source.observers.pop()!
		const lastSlot = source.observerSlots.pop()!

		if (slot < source.observers.length) {
			source.observers[slot] = lastObs
			source.observerSlots[slot] = lastSlot
			lastObs.sourceSlots[lastSlot] = slot
		}
	}
}

/** Phase 1 (Push): Mark downstream memos STALE/PENDING and enqueue effects. */
export const markDownstream = (signal: SignalNode): void => {
	const {observers} = signal
	for (let i = 0; i < observers.length; i++) {
		const obs = observers[i]!
		if (obs.state === CLEAN) {
			obs.state = STALE
			if (obs.pure) {
				updates.push(obs)
				// Propagate PENDING down through memo chains
				if ("observers" in obs) {
					markPending(obs as unknown as SignalNode)
				}
			} else {
				effects.push(obs)
			}
		} else if (obs.state === PENDING) {
			obs.state = STALE
		}
	}

	if (batchDepth === 0 && !flushing) {
		flushQueues()
	}
}

const markPending = (signal: SignalNode): void => {
	const {observers} = signal

	for (let i = 0; i < observers.length; i++) {
		const obs = observers[i]!
		if (obs.state === CLEAN) {
			obs.state = PENDING
			if (obs.pure) {
				updates.push(obs)
				if ("observers" in obs) {
					markPending(obs as unknown as SignalNode)
				}
			} else {
				effects.push(obs)
			}
		}
	}
}

/** Phase 2 (Pull): Settle all pure memos first, then run DOM/side effects once. */
export const flushQueues = (): void => {
	if (flushing) return
	flushing = true
	try {
		while (updates.length > 0 || effects.length > 0) {
			while (updates.length > 0) {
				const memo = updates.shift()!
				if (memo.state !== CLEAN) {
					memo.updateIfNecessary ? memo.updateIfNecessary() : memo.fn()
				}
			}
			while (effects.length > 0) {
				const eff = effects.shift()!
				if (eff.state !== CLEAN) {
					if (eff.state === PENDING) {
						pullSources(eff)
					}
					if (eff.state === STALE) {
						eff.fn()
					}
				}
			}
		}
	} finally {
		flushing = false
	}
}

/** Pull upstream memos so a PENDING computation knows if it actually became STALE. */
export const pullSources = (comp: Computation): void => {
	const {sources} = comp
	for (let i = 0; i < sources.length; i++) {
		const src = sources[i] as unknown as Computation
		if (src.pure && src.state !== CLEAN) {
			src.updateIfNecessary ? src.updateIfNecessary() : src.fn()
		}
		if (comp.state === STALE) return
	}
	comp.state = CLEAN
}

/** Defer queue flushing until the outermost batch completes. */
export const batch = <T>(fn: () => T): T => {
	batchDepth++
	try {
		return fn()
	} finally {
		batchDepth--
		if (batchDepth === 0 && !flushing) {
			flushQueues()
		}
	}
}

/** Execute without recording signal reads as dependencies of the current observer. */
export const untrack = <T>(fn: () => T): T => {
	const prev = currentObserver
	currentObserver = null
	try {
		return fn()
	} finally {
		currentObserver = prev
	}
}

// import type {Listener} from "../types.ts"
//
// let currentListener: Listener | null = null
// let batchDepth = 0
// const pendingListeners = new Set<Listener>()
// const FLUSH_BUF: Listener[] = new Array(256)
//
// export const getCurrentListener = (): Listener | null => currentListener
//
// export const setCurrentListener = (listener: Listener | null): void => {
// 	currentListener = listener
// }
//
// export const trackDependency = (subscribers: Set<Listener>): void => {
// 	if (currentListener !== null) {
// 		subscribers.add(currentListener)
// 		if (!currentListener.deps) {
// 			currentListener.deps = new Set()
// 		}
// 		currentListener.deps.add(subscribers)
// 	}
// }
//
// export const cleanupListener = (listener: Listener): void => {
// 	if (!listener.deps) return
// 	for (const depSet of listener.deps) {
// 		depSet.delete(listener)
// 	}
// 	listener.deps.clear()
// }
//
// export const scheduleListener = (listener: Listener): void => {
// 	if (batchDepth > 0) {
// 		pendingListeners.add(listener)
// 	} else {
// 		listener()
// 	}
// }
//
// /** Notify all listeners in a subscriber set without allocating intermediate arrays. */
// export const notifySubscribers = (subscribers: Set<Listener>): void => {
// 	const size = subscribers.size
// 	if (size === 0) return
//
// 	if (size === 1) {
// 		const single = subscribers.values().next().value!
// 		scheduleListener(single)
// 		return
// 	}
//
// 	let count = 0
// 	for (const listener of subscribers) {
// 		FLUSH_BUF[count++] = listener
// 	}
// 	for (let i = 0; i < count; i++) {
// 		const listener = FLUSH_BUF[i]!
// 		FLUSH_BUF[i] = undefined!
// 		scheduleListener(listener)
// 	}
// }
//
// /** Defer subscribed effects until the outermost batch completes. */
// export const batch = <T>(fn: () => T): T => {
// 	batchDepth++
// 	try {
// 		return fn()
// 	} finally {
// 		batchDepth--
// 		if (batchDepth === 0 && pendingListeners.size > 0) {
// 			let count = 0
// 			for (const listener of pendingListeners) {
// 				FLUSH_BUF[count++] = listener
// 			}
// 			pendingListeners.clear()
// 			for (let i = 0; i < count; i++) {
// 				const listener = FLUSH_BUF[i]!
// 				FLUSH_BUF[i] = undefined!
// 				listener()
// 			}
// 		}
// 	}
// }
//
// /** Execute without recording signal reads as dependencies of the current effect. */
// export const untrack = <T>(fn: () => T): T => {
// 	const prevListener = currentListener
// 	currentListener = null
// 	try {
// 		return fn()
// 	} finally {
// 		currentListener = prevListener
// 	}
// }
