import {afterEach, describe, expect, it, rstest} from "rstack/test"
import {createEffect, createSignal, onCleanup, type ParentProps, bindValue, bindChecked} from "../src"
import {textContents} from "./support.ts"
import {cleanup, render} from "../src/test"

afterEach(() => {
	cleanup()
})

describe("Altera: DOM rendering", () => {
	it("applies use: directives with reactive updates and cleans them up on unmount", () => {
		const [label, setLabel] = createSignal("initial")
		const events: string[] = []

		const trackAction = (node: HTMLElement, param: string) => {
			events.push(`mount:${node.tagName}:${param}`)
			return {
				update(nextParam: string) {
					events.push(`update:${nextParam}`)
				},
				destroy() {
					events.push("destroy")
				},
			}
		}

		const {unmount} = render(() => <div use:trackAction={label()}/>)
		expect(events).toEqual(["mount:DIV:initial"])

		setLabel("updated")
		expect(events).toEqual(["mount:DIV:initial", "update:updated"])

		unmount()
		expect(events).toEqual(["mount:DIV:initial", "update:updated", "destroy"])
	})

	it("toggles class: directives reactively without clobbering base classes", () => {
		const [active, setActive] = createSignal(false)
		const {container} = render(() => (
			<button class="btn" class:is-active={active()} class:static-flag>
				Save
			</button>
		))

		const btn = container.querySelector("button")!
		expect(btn.classList.contains("btn")).toBe(true)
		expect(btn.classList.contains("static-flag")).toBe(true)
		expect(btn.classList.contains("is-active")).toBe(false)

		setActive(true)
		expect(btn.classList.contains("btn")).toBe(true)
		expect(btn.classList.contains("is-active")).toBe(true)
	})

	it("supports two-way binding via use:bindValue and use:bindChecked", () => {
		const nameSignal = createSignal("Ada")
		const agreedSignal = createSignal(false)

		const {container} = render(() => (
			<form>
				<input type="text" use:bindValue={nameSignal}/>
				<input type="checkbox" use:bindChecked={agreedSignal}/>
			</form>
		))

		const [textInput, checkbox] = Array.from(container.querySelectorAll("input"))
		expect(textInput!.value).toBe("Ada")
		expect(checkbox!.checked).toBe(false)

		// DOM -> Signal
		textInput!.value = "Grace"
		textInput!.dispatchEvent(new Event("input", {bubbles: true}))
		expect(nameSignal[0]()).toBe("Grace")

		checkbox!.checked = true
		checkbox!.dispatchEvent(new Event("change", {bubbles: true}))
		expect(agreedSignal[0]()).toBe(true)

		// Signal -> DOM
		nameSignal[1]("Linus")
		agreedSignal[1](false)
		expect(textInput!.value).toBe("Linus")
		expect(checkbox!.checked).toBe(false)
	})

	it("removes stale inline style keys and preserves aria-*='false' attributes", () => {
		const [style, setStyle] = createSignal<Record<string, string>>({
			color: "red",
			opacity: "0.5",
		})
		const [expanded, setExpanded] = createSignal(false)

		const {container} = render(() => (
			<div style={style()} aria-expanded={expanded()}/>
		))

		const div = container.firstElementChild as HTMLElement
		expect(div.style.color).toBe("red")
		expect(div.style.opacity).toBe("0.5")
		expect(div.getAttribute("aria-expanded")).toBe("false")

		setStyle({color: "blue"})
		setExpanded(true)
		expect(div.style.color).toBe("blue")
		expect(div.style.opacity).toBe("")
		expect(div.getAttribute("aria-expanded")).toBe("true")
	})
	it("renders intrinsic elements, attributes, and nested children", () => {
		const {container} = render(() => (
			<section id="hero" class="card primary" data-testid="banner">
				<h1>Welcome</h1>
				<p>Synergy UI</p>
			</section>
		))

		const section = container.querySelector("section")
		expect(section).not.toBeNull()
		expect(section?.id).toBe("hero")
		expect(section?.className).toBe("card primary")
		expect(section?.getAttribute("data-testid")).toBe("banner")
		expect(section?.querySelector("h1")?.textContent).toBe("Welcome")
		expect(section?.querySelector("p")?.textContent).toBe("Synergy UI")
	})

	it("supports fragments, arrays, and null children", () => {
		const items = ["One", "Two", "Three"]
		const {container} = render(() => (
			<>
				<span>Header</span>
				<ul>
					{items.map((item) => <li>{item}</li>)}
					{null}
				</ul>
			</>
		))

		expect(container.querySelector("span")?.textContent).toBe("Header")
		expect(textContents(container.querySelectorAll("li"))).toEqual(["One", "Two", "Three"])
	})

	it("maps className to the DOM class attribute and assigns refs", () => {
		let referencedElement: HTMLElement | undefined
		const {container} = render(() => (
			<div
				className="using-class-name"
				ref={(element) => {
					referencedElement = element
				}}
			/>
		))

		expect(container.firstElementChild?.className).toBe("using-class-name")
		expect(referencedElement).toBe(container!.firstElementChild)
	})

	it("disposes the mounted owner and clears its DOM", () => {
		const {unmount, container} = render(() => <section>Mounted</section>)
		expect(container.textContent).toBe("Mounted")

		unmount()
		expect(container.innerHTML).toBe("")
	})
})

describe("Altera: Reactivity", () => {
	it("updates text, attributes, and event-driven signals", () => {
		const [count, setCount] = createSignal(0)
		const [active, setActive] = createSignal(false)
		const {container, unmount} = render(() => (
			<div>
				<span class={() => (active() ? "on" : "off")}>
					{() => `Count: ${count()}`}
				</span>
				<button
					type="button"
					disabled={active}
					onClick={() => setCount((current) => current + 1)}
				>
					Increment
				</button>
			</div>
		))

		const span = container.querySelector("span")!
		const button = container.querySelector("button")!
		expect(span.textContent).toBe("Count: 0")
		expect(span.className).toBe("off")
		expect(button.disabled).toBe(false)

		button.click()
		expect(span.textContent).toBe("Count: 1")
		setActive(true)
		expect(span.className).toBe("on")
		expect(button.disabled).toBe(true)
	})

	it("runs effect cleanups when the mounted owner is disposed", () => {
		const events: string[] = []

		const Widget = () => {
			createEffect(() => {
				events.push("mounted")
				onCleanup(() => events.push("unmounted"))
			})
			return <div class="widget">Ready</div>
		}

		const {container, unmount} = render(() => <Widget/>)
		expect(container.querySelector(".widget")?.textContent).toBe("Ready")
		expect(events).toEqual(["mounted"])

		unmount()
		expect(events).toEqual(["mounted", "unmounted"])
	})

	it("does not rerun components for unrelated parent signal updates", () => {
		const componentRuns = rstest.fn()
		const [parentSignal, setParentSignal] = createSignal("a")


		const Badge = (props: ParentProps<{ label: string }>) => {
			componentRuns()
			return (
				<div class="badge">
					<strong>{props.label}</strong>
					{props.children}
				</div>
			)
		}

		const {container} = render(() => (
			<div>
				<p>{() => parentSignal()}</p>
				<Badge label="Pro">
					<span>Member</span>
				</Badge>
			</div>
		))

		expect(componentRuns).toHaveBeenCalledTimes(1)
		expect(container.querySelector(".badge strong")?.textContent).toBe("Pro")
		expect(container.querySelector(".badge span")?.textContent).toBe("Member")

		setParentSignal("b")
		expect(componentRuns).toHaveBeenCalledTimes(1)
		expect(container.querySelector("p")?.textContent).toBe("b")
	})
})


