import {describe, expect, it} from "rstack/test"
import {
	createSignal,
	For,
	Match,
	Show,
	Switch,
} from "../src"
import {render} from "../src/test"
import {textContents} from "./support.ts"

describe("Altera: Control Flow", () => {
	it("supports keyed `Show` render props and updates when the value changes", () => {
		const [user, setUser] = createSignal<{ name: string } | null>(null)
		const {container, unmount} = render(() => (
			<Show when={user} fallback={<p>Signed out</p>}>
				{(current) => <p class="user">{current.name}</p>}
			</Show>
		))

		expect(container.textContent).toBe("Signed out")
		setUser({name: "Ada"})
		expect(container.querySelector(".user")?.textContent).toBe("Ada")
		setUser({name: "Grace"})
		expect(container.querySelector(".user")?.textContent).toBe("Grace")
		unmount()
	})

	it("renders the first matching `Switch` branch and fallback", () => {
		const [state, setState] = createSignal("loading")
		const {container, unmount} = render(() => (
			<Switch fallback={<p>Unknown</p>}>
				<Match when={() => state() === "loading"}>
					<p>Loading</p>
				</Match>
				<Match when={() => state() === "ready"}>
					<p>Ready</p>
				</Match>
			</Switch>
		))

		expect(container.textContent).toBe("Loading")
		setState("ready")
		expect(container.textContent).toBe("Ready")
		setState("missing")
		expect(container.textContent).toBe("Unknown")
		unmount()
	})

	it("renders `For` fallback for empty lists and removes it when rows arrive", () => {
		const [items, setItems] = createSignal<readonly string[]>([])
		const {container, unmount} = render(() => (
			<ul>
				<For each={items} fallback={<li class="empty">Empty</li>}>
					{(item) => <li>{item}</li>}
				</For>
			</ul>
		))

		expect(container.querySelector(".empty")?.textContent).toBe("Empty")
		setItems(["one", "two"])
		expect(Array.from(container.querySelectorAll("li"), (item) => item.textContent))
			.toEqual(["one", "two"])

		setItems([])
		expect(container.querySelectorAll("li")).toHaveLength(1)
		expect(container.querySelector(".empty")?.textContent).toBe("Empty")
		unmount()
	})

	it("renders, reorders, and removes `For` rows while retaining keyed row nodes", () => {
		interface Todo {
			id: number
			text: string
		}

		const first: Todo = {id: 1, text: "First"}
		const second: Todo = {id: 2, text: "Second"}
		const third: Todo = {id: 3, text: "Third"}
		const [todos, setTodos] = createSignal<readonly Todo[]>([first, second])

		const {container} = render(() => (
			<ul>
				<For each={todos}>
					{(todo, index) => (
						<li data-id={String(todo.id)}>
							{() => `${index()}: ${todo.text}`}
						</li>
					)}
				</For>
			</ul>
		))

		const initialRows = Array.from(container.querySelectorAll("li"))
		expect(textContents(container.querySelectorAll("li"))).toEqual([
			"0: First",
			"1: Second",
		])

		setTodos([second, third, first])
		const reorderedRows = Array.from(container.querySelectorAll("li"))
		expect(textContents(container.querySelectorAll("li"))).toEqual([
			"0: Second",
			"1: Third",
			"2: First",
		])
		expect(reorderedRows[0]).toBe(initialRows[1])
		expect(reorderedRows[2]).toBe(initialRows[0])

		setTodos([third])
		expect(textContents(container.querySelectorAll("li"))).toEqual(["0: Third"])
		expect(container.querySelector("li")?.getAttribute("data-id")).toBe("3")
	})

	it("switches `Show` between fallback and content as its condition changes", () => {
		const [loggedIn, setLoggedIn] = createSignal(false)
		const {container} = render(() => (
			<Show when={loggedIn} fallback={<p class="guest">Please sign in</p>}>
				<p class="user">Welcome back</p>
			</Show>
		))

		expect(container.querySelector(".guest")?.textContent).toBe("Please sign in")
		expect(container.querySelector(".user")).toBeNull()

		setLoggedIn(true)
		expect(container.querySelector(".guest")).toBeNull()
		expect(container.querySelector(".user")?.textContent).toBe("Welcome back")

		setLoggedIn(false)
		expect(container.querySelector(".guest")?.textContent).toBe("Please sign in")
		expect(container.querySelector(".user")).toBeNull()
	})
})
