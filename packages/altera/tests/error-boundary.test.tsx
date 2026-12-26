import {afterEach, describe, expect, it, rstest} from "rstack/test"
import {createEffect, createSignal, ErrorBoundary, useErrorHandler, Show} from "../src"
import {cleanup, render} from "../src/test"

afterEach(() => {
	cleanup()
})

describe("Altera: ErrorBoundary", () => {
	it("catches synchronous render errors and resets back to children", () => {
		const [shouldThrow, setShouldThrow] = createSignal(true)
		const onErrorSpy = rstest.fn()

		const Bomb = () => {
			if (shouldThrow()) {
				throw new Error("boom during render")
			}
			return <p class="recovered">Healthy</p>
		}

		const {container} = render(() => (
			<ErrorBoundary
				onError={onErrorSpy}
				fallback={(err, reset) => (
					<div class="fallback">
						<span>{err instanceof Error ? err.message : String(err)}</span>
						<button
							type="button"
							onClick={() => {
								setShouldThrow(false)
								reset()
							}}
						>
							Retry
						</button>
					</div>
				)}
			>
				<Bomb/>
			</ErrorBoundary>
		))

		expect(onErrorSpy).toHaveBeenCalledTimes(1)
		expect(container.querySelector(".fallback span")?.textContent).toBe("boom during render")

		container.querySelector("button")!.click()
		expect(container.querySelector(".fallback")).toBeNull()
		expect(container.querySelector(".recovered")?.textContent).toBe("Healthy")
	})

	it("catches errors thrown inside reactive effects", () => {
		const [step, setStep] = createSignal(0)

		const EffectBomb = () => {
			createEffect(() => {
				if (step() > 0) {
					throw new Error("boom in effect")
				}
			})
			return <p class="ok">Running</p>
		}

		const {container} = render(() => (
			<ErrorBoundary
				fallback={(err) => (
					<p class="effect-err">{err instanceof Error ? err.message : String(err)}</p>
				)}
			>
				<EffectBomb/>
			</ErrorBoundary>
		))

		expect(container.querySelector(".ok")?.textContent).toBe("Running")

		setStep(1)
		expect(container.querySelector(".ok")).toBeNull()
		expect(container.querySelector(".effect-err")?.textContent).toBe("boom in effect")
	})

	it("reports manual errors via useErrorHandler to the nearest boundary", () => {
		const Trigger = () => {
			const report = useErrorHandler()
			return (
				<button type="button" onClick={() => report(new Error("manual failure"))}>
					Fail
				</button>
			)
		}

		const {container} = render(() => (
			<ErrorBoundary
				fallback={(err) => (
					<p class="manual-err">{err instanceof Error ? err.message : String(err)}</p>
				)}
			>
				<Trigger/>
			</ErrorBoundary>
		))

		container.querySelector("button")!.click()
		expect(container.querySelector(".manual-err")?.textContent).toBe("manual failure")
	})
})
