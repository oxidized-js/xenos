import { mount, createSignal, createResource, Show } from "@synergy-js/altera"

const Counter = () => {
	const [count, setCount] = createSignal(0, {name: "Counter"})
	
	const [result] = createResource<{ ok: boolean }>(
		async () => {
			const res = await fetch("/api/health")
			if (!res.ok) throw new Error(`HTTP ${res.status}`)
			return res.json()
		},
		{ name: "fetch" },
	)
	
	return (
		<div class="p-4">
			<Show when={result()?.ok} fallback={"Fuck"}>
				<div>
					{String(result()?.ok)}
				</div>
			</Show>
			<p>Count: {count()}</p>
			<button onClick={setCount((_n) => count() + 1)}>
				Click me
			</button>
		</div>
	)
}

const Home = () => {
	return (
		<div>
			<Counter/>
		</div>
	)
}

mount(() => <Home/>, document.getElementById("root")!)
