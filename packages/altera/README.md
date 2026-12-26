<div align="center">
<h1>Altera</h1>
  <img src="assets/logo.svg" alt="altera logo" />
  <h3>
Fine-grained, signals based reactive JSX
  </h3>
</div>

## Why Altera?
- Components run once as setup functions
- Automatic/development JSX runtimes with `mount()` and owner-aware disposal
- Reactive attributes, children and event handlers on native elements
- Control-flow components: `Show`, `For`, `Switch`/`Match`
- Typed context with `createContext(defaultValue)` and `<Context.Provider>`
- `mergeProps()` and `splitProps()` that preserve reactive getters

## Project Setup
### Rsbuild
```shell
pnpm add -D @altera-js/rsbuild-plugin-altera @altera-js/altera
```

```ts
import {defineConfig} from "@rsbuild/core"
import {alteraPlugin} from "@altera-js/rsbuild-plugin-altera"

export default defineConfig({
	plugins: [alteraPlugin()],
})
```

### Vite
```shell
pnpm add -D @synergy-js/vite-plugin-altera @synergy-js/altera
```
```ts
import {defineConfig} from "vite"
import {alteraPlugin} from "@altera-js/vite-plugin-altera"

export default defineConfig({
	plugins: [alteraPlugin()]
})
```


## Examples
### Components
```tsx
import {mount, createSignal} from "@altera-js/altera"

const Counter = () => {
	const [count, setCount] = createSignal(0)

	return (
		<button onClick={() => setCount((n) => n + 1)}>
			Count: {count()}
		</button>
	)
}

const dispose = mount(() => <Counter/>, "#root")
// dispose() unmounts and cleans up effects
```

### Control flow
```tsx
import {For, Match, Show, Switch} from "@altera-js/altera"

<Show when={user()} fallback={<p>Loading…</p>}>
{(value) => <h1>{value.name}</h1>}
</Show>

<For each={todos()} fallback={<p>No todos</p>}>
	{(todo, index) => <li>{index() + 1}: {todo.title}</li>}
</For>

<Switch fallback={<p>Not found</p>}>
	<Match when={isLoading()}><p>Loading…</p></Match>
	<Match when={user()}>{(value) => <p>{value.name}</p>}</Match>
</Switch>
```

### Directives
```tsx
const El = () => (
  <div 
    use:focus 
	use:track={label()}
	class:static-flag
	class:active={isActive()} 
	style:color={color()}
	style:backgroundColor="black"
  />
)
```

### Stores
```ts
// Use `createStore(initial)` for property-level reactive objects and `createResource(source, fetcher)` for
// source-driven async data.
```

## Signals
```ts
import {
	batch,
	createEffect,
	createMemo,
	createSignal,
	onCleanup,
	runWithOwner,
} from "@altera-js/altera"

const [count, setCount] = createSignal(0)
const doubled = createMemo(() => count() * 2)
const owner = runWithOwner(() => {
	// `createEffect` runs immediately and reruns when a value it reads changes. 
	createEffect(() => {
		console.log(doubled())
		// Register teardown with `onCleanup` inside the effect
		onCleanup(() => console.log("effect rerun or disposed"))
	})
})

batch(() => {
	setCount(1)
	setCount(2)
})
owner.dispose()
```

## Server Side Rendering (SSR)

`renderToString()` serializes basic JSX synchronously. It does not hydrate markup, and
DOM-dependent control-flow components require a browser DOM.

## Project Structure
```
packages/
    ├── 📁 altera/
    │   └── 📁 src/
    │       ├── 📁 compiler/
    │       ├── 📁 signals/
    │       ├── 📁 test/
    │       └── 📁 web/
    ├── 📁 dev-tools/
    ├── 📁 docs/
    ├── 📁 router/
    ├── 📁 rsbuild-plugin/
    └── 📁 testing-framework/

```

| Folder                             | Contents                                                                                                          |
|------------------------------------|-------------------------------------------------------------------------------------------------------------------|
| `packages/altera/src/compiler`           | signals, effects, memos, stores, resources, batching and ownership                                                |
| `packages/altera/src/signals`           | signals, effects, memos, stores, resources, batching and ownership                                                |
| `packages/altera/src/test`           | signals, effects, memos, stores, resources, batching and ownership                                                |
| `packages/altera/src/web`           | Web runtime, `mount`, JSX runtimes, `Show`, `For`, `Switch`, `Match`, `createContext`, `mergeProps`, `splitProps`                                              |
| `packages/router`            | `Router`, `Outlet`, `A`, hooks and route types                                                                    |                                                       |
| `packages/dev-tools`             | Development overlay for tracking signals/reactivity                                                               |
| `rsbuild-plugin-altera` | Plugin for integrating Altera into Rsbuild projects                                                               |
| `vite-plugin-altera`    | Plugin for integrating Altera into Vite projects                                                                  |

## License

MIT

## Contributing

1. Fork or branch from `main`.
2. Ensure tests and builds pass for affected packages.
3. Follow [Conventional Commits](https://conventionalcommits.org) (`feat(altera): ...`, `fix(altera-router): ...`).

## Acknowledgements

[Rstack](https://rstack.rs) (`rsbuild, rstest, rslib`)
