import {describe, expect, it} from "rstack/test"
import {runTransform} from "../src/compiler"

describe("Altera: Compiler", () => {
	describe("static <template> hoisting", () => {
		it("hoists a standalone static element in expression position without extra braces", () => {
			const input = `
				const Card = () => (
					<section id="hero" className="card primary" data-testid="banner">
						<h1>Welcome</h1>
						<p>Altera UI</p>
					</section>
				)
			`
			const {code} = runTransform(input, "Card.tsx")

			expect(code).toContain(`import { template as _template } from "@synergy-js/altera";`)
			expect(code).toContain(
				`const _tmpl$1 = /*#__PURE__*/ _template("<section id=\\"hero\\" class=\\"card primary\\" data-testid=\\"banner\\"><h1>Welcome</h1><p>Altera UI</p></section>");`,
			)
			expect(code).toContain("const Card = () => (\n\t\t\t\t\t_tmpl$1()\n\t\t\t\t)")
		})

		it("wraps hoisted templates in {...} when nested inside JSX elements, fragments, or components", () => {
			const input = `
				const App = () => (
					<main>
						<header class="top"><h1>Title</h1></header>
						<p>{count()}</p>
						<>
							<span>One</span>
							<span>Two</span>
						</>
						<Card>
							<footer class="foot">Done</footer>
						</Card>
					</main>
				)
			`
			const {code} = runTransform(input, "App.tsx")

			expect(code).toContain(`const _tmpl$1 = /*#__PURE__*/ _template("<header class=\\"top\\"><h1>Title</h1></header>");`)
			expect(code).toContain(`const _tmpl$2 = /*#__PURE__*/ _template("<span>One</span>");`)
			expect(code).toContain(`const _tmpl$3 = /*#__PURE__*/ _template("<span>Two</span>");`)
			expect(code).toContain(`const _tmpl$4 = /*#__PURE__*/ _template("<footer class=\\"foot\\">Done</footer>");`)

			const normalized = code.replace(/\s+/g, " ")
			expect(normalized).toContain("{_tmpl$1()}")
			expect(normalized).toContain("<> {_tmpl$2()} {_tmpl$3()} </>")
			expect(normalized).toContain("__children={() => (<> {_tmpl$4()} </>)}")
			// Dynamic sibling still wraps its reactive expression
			expect(code).toContain("{() => (count())}")
		})

		it("serializes void elements, boolean attributes, and static literal expressions", () => {
			const input = `
				const Form = () => (
					<div hidden={true} disabled={false} tabIndex={0}>
						<input type="text" required />
						<br />
						<span>{"Static"}{42}{null}{false}</span>
					</div>
				)
			`
			const {code} = runTransform(input, "Form.tsx")

			expect(code).toContain(
				`const _tmpl$1 = /*#__PURE__*/ _template("<div hidden tabIndex=\\"0\\"><input type=\\"text\\" required><br><span>Static42</span></div>");`,
			)
			expect(code).toContain("_tmpl$1()")
		})

		it("does not hoist elements with events, refs, directives, components, or SVG tags", () => {
			const input = `
				const Interactive = () => (
					<div>
						<button onClick={handleClick}>Click</button>
						<input ref={inputRef} />
						<div use:tooltip={tip()} />
						<span class:active={isActive()} />
						<p style:color={color()} />
						<svg viewBox="0 0 10 10"><circle cx="5" cy="5" r="5" /></svg>
						<CustomWidget />
					</div>
				)
			`
			const {code} = runTransform(input, "Interactive.tsx")

			expect(code).not.toContain("_template(")
			expect(code).not.toContain("_tmpl$")
		})
	})

	describe("directives & reactive bindings", () => {
		it("compiles use:, class:, and style: directives into internal props", () => {
			const input = `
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
			`
			const {code} = runTransform(input, "El.tsx")

			expect(code).toContain(`__use={[[focus, undefined], [track, () => (label())]]}`)
			expect(code).toContain(`__classList={{ "static-flag": true, "active": () => (isActive()) }}`)
			expect(code).toContain(`__styleList={{ "color": () => (color()), "backgroundColor": "black" }}`)

		})
	})
})
