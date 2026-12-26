import {createEffect, createSignal, getOwner, handleOwnerError, onCleanup, onError, runWithOwnerWithParent} from "../../signals"
import type {JSXChild, JSXElement} from "../../types.ts"
import {renderFragment} from "../utils.js"

export type ErrorBoundaryFallback = (err: unknown, reset: () => void) => JSXElement

export interface ErrorBoundaryProps {
	fallback: JSXChild | ErrorBoundaryFallback
	onError?: (err: unknown) => void
	children?: JSXChild
}

/** Report an error to the nearest ErrorBoundary, or throw if none exists. */
export const useErrorHandler = (): ((err: unknown) => void) => {
	const owner = getOwner()
	return (err: unknown) => handleOwnerError(err, owner)
}

/** Catch synchronous and reactive child errors and display a fallback that can reset the boundary. */
export const ErrorBoundary = (props: ErrorBoundaryProps): JSXElement => {
	const parentOwner = getOwner()
	const [error, setError] = createSignal<unknown>(undefined)
	const anchor = document.createComment("altera-error-boundary")
	const container = document.createDocumentFragment()
	container.appendChild(anchor)

	let activeNodes: Node[] = []
	let disposeBranch: (() => void) | null = null
	let caught = false
	let lastError: unknown = undefined

	const clearBranch = (): void => {
		disposeBranch?.()
		disposeBranch = null
		for (let i = 0; i < activeNodes.length; i++) {
			activeNodes[i].parentNode?.removeChild(activeNodes[i])
		}
		activeNodes = []
	}

	const handleError = (err: unknown): void => {
		if (caught) return
		caught = true
		lastError = err
		props.onError?.(err)
		setError(() => err ?? new Error("Unknown error"))
	}

	const reset = (): void => {
		caught = false
		lastError = undefined
		setError(undefined)
	}

	createEffect(() => {
		const currentErr = error()
		clearBranch()

		if (currentErr !== undefined) {
			const owned = runWithOwnerWithParent(() => {
				const fb =
					typeof props.fallback === "function"
						? (props.fallback as ErrorBoundaryFallback)(lastError, reset)
						: props.fallback
				return renderFragment(fb)
			}, parentOwner)

			disposeBranch = owned.dispose
			activeNodes = Array.from(owned.result.dom.childNodes)
			anchor.parentNode?.insertBefore(owned.result.dom, anchor.nextSibling)
			return
		}

		const owned = runWithOwnerWithParent(() => {
			onError(handleError)
			const resolved =
				typeof props.children === "function"
					? (props.children as () => JSXChild)()
					: props.children
			return renderFragment(resolved)
		}, parentOwner)

		if (!caught) {
			disposeBranch = owned.dispose
			activeNodes = Array.from(owned.result.dom.childNodes)
			anchor.parentNode?.insertBefore(owned.result.dom, anchor.nextSibling)
		} else {
			owned.dispose()
		}
	})

	onCleanup(clearBranch)

	return {tagName: "", props: {}, children: [], dom: container}
}
