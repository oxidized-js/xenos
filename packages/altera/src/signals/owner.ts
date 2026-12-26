import type {BaseContext, Listener, Owner} from "../types.ts"

export interface TrackedSignal {
	name?: string
	read: () => unknown
	subscribers: Set<Listener>
}

export interface DevOwner extends Owner {
	name?: string
	children: Set<DevOwner>
	signals: TrackedSignal[]
	dispose: () => void
	onError?: (err: unknown) => void
}

let currentOwner: DevOwner | null = null
const rootOwners = new Set<DevOwner>()
const treeListeners = new Set<() => void>()

const notifyTree = (): void => {
	for (const fn of treeListeners) {
		fn()
	}
}

export const onError = (fn: (err: unknown) => void): void => {
	if (currentOwner !== null) {
		currentOwner.onError = fn
	}
}

export const handleOwnerError = (err: unknown, startOwner: DevOwner | null = currentOwner): void => {
	let cursor: DevOwner | null = startOwner
	while (cursor !== null) {
		if (cursor.onError !== undefined) {
			cursor.onError(err)
			return
		}
		cursor = cursor.parent as DevOwner | null
	}
	throw err
}

export const getRootOwners = (): ReadonlySet<DevOwner> => rootOwners

export const subscribeOwnerTree = (fn: () => void): (() => void) => {
	treeListeners.add(fn)
	return () => treeListeners.delete(fn)
}

export const registerSignalOnOwner = (signal: TrackedSignal): void => {
	if (currentOwner !== null) {
		currentOwner.signals.push(signal)
	}
}

export const onCleanup = (fn: () => void): void => {
	if (currentOwner !== null) {
		currentOwner.cleanups.push(fn)
	}
}

export const getOwner = (): DevOwner | null => currentOwner

const createOwner = <T>(
	fn: () => T,
	contextEntry?: { id: symbol; value: unknown },
	parentOwner: DevOwner | null = null,
	name?: string,
): { result: T; dispose: () => void } => {
	const contexts = new Map<symbol, unknown>()
	if (contextEntry !== undefined) {
		contexts.set(contextEntry.id, contextEntry.value)
	}

	let disposed = false

	const dispose = (): void => {
		if (disposed) {
			return
		}
		disposed = true

		// Dispose nested child owners first (bottom-up)
		for (const child of Array.from(owner.children)) {
			child.dispose()
		}
		owner.children.clear()

		// Run owner cleanups in reverse registration order
		for (let i = owner.cleanups.length - 1; i >= 0; i--) {
			owner.cleanups[i]!()
		}
		owner.cleanups.length = 0
		owner.signals.length = 0

		if (parentOwner !== null) {
			parentOwner.children.delete(owner)
		}

		else {
			rootOwners.delete(owner)
		}
		notifyTree()
	}

	const owner: DevOwner = {
		parent: parentOwner,
		cleanups: [],
		contexts,
		name,
		children: new Set(),
		signals: [],
		dispose,
	}

	if (parentOwner !== null) {
		parentOwner.children.add(owner)
	}
	else {
		rootOwners.add(owner)
	}

	notifyTree()

	const prevOwner = currentOwner
	currentOwner = owner

	try {
		const result = fn()
		return { result, dispose }
	}
	catch (err) {
		handleOwnerError(err, owner)
		return { result: undefined as T, dispose }
	}
	finally {
		currentOwner = prevOwner
	}
}

export const runWithOwner = <T>(
	fn: () => T,
	contextEntry?: { id: symbol; value: unknown },
	name?: string,
): { result: T; dispose: () => void } => createOwner(fn, contextEntry, currentOwner, name)

export const runWithOwnerWithParent = <T>(
	fn: () => T,
	parentOwner: Owner | null,
	name?: string,
): { result: T; dispose: () => void } => createOwner(fn, undefined, parentOwner as DevOwner | null, name)

export const useContext = <T>(context: BaseContext<T>): T => {
	let cursor: Owner | null = currentOwner
	while (cursor !== null) {
		if (cursor.contexts.has(context.id)) {
			return cursor.contexts.get(context.id) as T
		}
		cursor = cursor.parent
	}
	return context.defaultValue
}
