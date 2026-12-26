import {createEffect, onCleanup} from "../signals"
import type {Accessor, ActionReturn, Setter} from "../types.ts"

export const bindValue = (
	el: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement,
	[read, write]: [Accessor<string>, Setter<string>],
): ActionReturn => {
	createEffect(() => {
		const next = read() ?? ""
		if (el.value !== next) {
			el.value = next
		}
	}, {name: "bind:value"})

	const onInput = (): void => {
		write(el.value)
	}
	el.addEventListener("input", onInput)
	onCleanup(() => el.removeEventListener("input", onInput))
}

export const bindChecked = (
	el: HTMLInputElement,
	[read, write]: [Accessor<boolean>, Setter<boolean>],
): ActionReturn => {
	createEffect(() => {
		const next = Boolean(read())
		if (el.checked !== next) {
			el.checked = next
		}
	}, {name: "bind:checked"})

	const onChange = (): void => {
		write(el.checked)
	}
	el.addEventListener("change", onChange)
	onCleanup(() => el.removeEventListener("change", onChange))
}
