import type {StoreSetter} from "../types.ts"
import {batch, getCurrentListener, markDownstream, type SignalNode, trackDependency} from "./scheduler.ts"

const RAW_TARGET = Symbol("altera.store.raw")

export interface StoreOptions {
	name?: string
}

export const createStore = <T extends object>(
	initial: T,
	_options?: StoreOptions,
): [T, StoreSetter<T>] => {
	const proxyCache = new WeakMap<object, object>()
	const propNodes = new WeakMap<object, Map<PropertyKey, SignalNode>>()

	const getNode = (target: object, key: PropertyKey): SignalNode => {
		let map = propNodes.get(target)
		if (!map) {
			map = new Map()
			propNodes.set(target, map)
		}
		let node = map.get(key)
		if (!node) {
			node = {observers: [], observerSlots: []}
			map.set(key, node)
		}
		return node
	}

	const notifyKey = (target: object, key: PropertyKey): void => {
		const map = propNodes.get(target)
		if (!map) {
			return
		}
		const node = map.get(key)
		if (node) {
			markDownstream(node)
		}
	}

	const wrap = <U extends object>(obj: U): U => {
		const raw = ((obj as Record<symbol, U>)[RAW_TARGET] ?? obj) as U
		const existing = proxyCache.get(raw)

		if (existing) {
			return existing as U
		}

		const proxy = new Proxy(raw, {
			get(target, key, receiver) {
				if (key === RAW_TARGET) {
					return raw
				}

				if (getCurrentListener() !== null && typeof key !== "symbol") {
					trackDependency(getNode(target, key))

					if (Array.isArray(target)) {
						trackDependency(getNode(target, "length"))
					}
				}

				const value = Reflect.get(target, key, receiver)
				return typeof value === "object" && value !== null ? wrap(value) : value
			},
			set(target, key, newValue, receiver) {
				const prevValue = Reflect.get(target, key, receiver)
				const nextRaw =
					typeof newValue === "object" && newValue !== null
						? ((newValue as Record<symbol, unknown>)[RAW_TARGET] ?? newValue)
						: newValue

				const changed = !Object.is(prevValue, nextRaw)
				const ok = Reflect.set(target, key, nextRaw, receiver)

				if (ok && changed && typeof key !== "symbol") {
					notifyKey(target, key)
					if (Array.isArray(target)) {
						notifyKey(target, "length")
					}
				}
				return ok
			},
			deleteProperty(target, key) {
				const hadKey = Object.prototype.hasOwnProperty.call(target, key)
				const ok = Reflect.deleteProperty(target, key)

				if (ok && hadKey && typeof key !== "symbol") {
					notifyKey(target, key)
					if (Array.isArray(target)) {
						notifyKey(target, "length")
					}
				}
				return ok
			},
		})

		proxyCache.set(raw, proxy)
		return proxy
	}

	const store = wrap(initial)

	const setStore: StoreSetter<T> = (recipe) => {
		batch(() => {
			recipe(store)
		})
	}

	return [store, setStore]
}
