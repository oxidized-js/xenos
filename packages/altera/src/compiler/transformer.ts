import MagicString, {type SourceMap} from "magic-string"
import {type Visitors, walk} from "zimmerframe"
import type {JsxNode, State} from "./types.ts"
import {isComponentTag, isDynamicExpr, parseJsx, trySerializeStaticElement, wrapExpr} from "./utils.ts"


export const runTransform = (source: string, id: string): { code: string; map: SourceMap } => {
	const templates: string[] = []
	const program = parseJsx(source)

	const s = new MagicString(source)
	const state: State = {componentChildren: []}

	const visitors: Visitors<JsxNode, State> = {
		JSXOpeningElement(node, {next}) {
			if (!isComponentTag(node.name)) {
				const directives: string[] = []
				const classToggles: string[] = []
				const styleProps: string[] = []

				for (const attr of node.attributes ?? []) {
					if (attr.type !== "JSXAttribute") {
						continue
					}

					// Handle `use:action={param}`, `class:name={cond}`, and `style:prop={val}`
					if (attr.name && typeof attr.name !== "string" && attr.name.type === "JSXNamespacedName") {
						const namespaced = attr.name as unknown as {
							namespace: { name: string }
							name: { name: string }
						}
						const ns = namespaced.namespace.name
						const targetName = namespaced.name.name
						const val = attr.value

						if (ns === "use") {
							if (val && typeof val !== "string" && val.type === "JSXExpressionContainer" && val.expression) {
								directives.push(`[${targetName}, () => (${source.slice(val.expression.start, val.expression.end)})]`)
							} else {
								directives.push(`[${targetName}, undefined]`)
							}
							s.remove(attr.start, attr.end)
							continue
						}

						if (ns === "class") {
							if (val && typeof val !== "string" && val.type === "JSXExpressionContainer" && val.expression) {
								const expr = val.expression
								const exprText = source.slice(expr.start, expr.end)
								const valueExpr = isDynamicExpr(expr) ? `() => (${exprText})` : exprText
								classToggles.push(`${JSON.stringify(targetName)}: ${valueExpr}`)
							} else if (!val) {
								classToggles.push(`${JSON.stringify(targetName)}: true`)
							}
							s.remove(attr.start, attr.end)
							continue
						}

						if (ns === "style") {
							if (val && typeof val !== "string") {
								if (val.type === "JSXExpressionContainer" && val.expression) {
									const expr = val.expression
									const exprText = source.slice(expr.start, expr.end)
									const valueExpr = isDynamicExpr(expr) ? `() => (${exprText})` : exprText
									styleProps.push(`${JSON.stringify(targetName)}: ${valueExpr}`)
								} else if (val.type === "Literal") {
									styleProps.push(`${JSON.stringify(targetName)}: ${source.slice(val.start, val.end)}`)
								}
							}
							s.remove(attr.start, attr.end)
							continue
						}
					}

					const name =
						attr.name && typeof attr.name !== "string" && attr.name.type === "JSXIdentifier"
							? (attr.name.name as string)
							: null
					if (!name || name === "ref" || name === "key") {
						continue
					}

					const val = attr.value
					if (val && typeof val !== "string" && val.type === "JSXExpressionContainer") {
						const expr = val.expression
						if (!expr || expr.type === "Identifier") continue
						if (
							name.length > 2 &&
							name.toLowerCase().startsWith("on") &&
							(expr.type === "ArrowFunctionExpression" ||
								expr.type === "FunctionExpression" ||
								expr.type === "MemberExpression")
						) {
							continue
						}
						wrapExpr(expr, s)
					}
				}

				const insertPos = node.selfClosing ? node.end - 2 : node.end - 1
				if (directives.length > 0) {
					s.appendLeft(insertPos, ` __use={[${directives.join(", ")}]}`)
				}
				if (classToggles.length > 0) {
					s.appendLeft(insertPos, ` __classList={{ ${classToggles.join(", ")} }}`)
				}
				if (styleProps.length > 0) {
					s.appendLeft(insertPos, ` __styleList={{ ${styleProps.join(", ")} }}`)
				}

				next()
				return
			}

			const getters: string[] = []
			for (const attr of node.attributes ?? []) {
				if (attr.type !== "JSXAttribute") continue
				if (!attr.name || typeof attr.name === "string" || attr.name.type !== "JSXIdentifier") {
					continue
				}
				const propName = attr.name.name as string
				if (propName === "key" || propName === "ref") continue

				const val = attr.value
				if (val && typeof val !== "string" && val.type === "JSXExpressionContainer") {
					const expr = val.expression
					if (expr && isDynamicExpr(expr)) {
						getters.push(`${propName}: () => (${source.slice(expr.start, expr.end)})`)
						s.remove(attr.start, attr.end)
					}
				}
			}

			if (getters.length > 0) {
				s.appendLeft(node.selfClosing ? node.end - 2 : node.end - 1, ` __getters={{ ${getters.join(", ")} }}`)
			}
			next()
		},

		JSXElement(node, {next, state, path}) {
			const insideComponentOpening = path.some(
				(p) => p.type === "JSXOpeningElement" && isComponentTag(p.name),
			)
			const staticHtml = insideComponentOpening ? null : trySerializeStaticElement(node)
			if (staticHtml !== null) {
				const idName = `_tmpl$${templates.length + 1}`
				templates.push(`const ${idName} = /*#__PURE__*/ _template(${JSON.stringify(staticHtml)});`)
				const parentType = path.at(-1)?.type
				const isJsxChild = parentType === "JSXElement" || parentType === "JSXFragment"
				s.overwrite(node.start, node.end, isJsxChild ? `{${idName}()}` : `${idName}()`)
				return
			}
			const opening = node.openingElement
			const children = node.children ?? []

			if (opening && isComponentTag(opening.name) && children.length > 0) {
				const nonEmpty = children.filter(
					(c) => !(c.type === "JSXText" && typeof c.value === "string" && c.value.trim() === ""),
				)
				const only = nonEmpty[0]
				const isRenderProp =
					nonEmpty.length === 1 &&
					only?.type === "JSXExpressionContainer" &&
					(only.expression?.type === "ArrowFunctionExpression" ||
						only.expression?.type === "FunctionExpression")

				if (!isRenderProp && nonEmpty.length > 0) {
					state.componentChildren.push({
						start: children[0]!.start,
						end: children[children.length - 1]!.end,
						insertPos: opening.end - 1,
					})
				}
				next()
				return
			}

			for (const child of children) {
				if (child.type === "JSXExpressionContainer") {
					wrapExpr(child.expression, s)
				}
			}
			next()
		},

		JSXFragment(node, {next}) {
			for (const child of node.children ?? []) {
				if (child.type === "JSXExpressionContainer") {
					wrapExpr(child.expression, s)
				}
			}
			next()
		},
	}

	walk(program, state, visitors)

	for (const {start, end, insertPos} of state.componentChildren.sort(
		(a, b) => a.end - a.start - (b.end - b.start),
	)) {
		const children = s.slice(start, end)
		s.remove(start, end)
		s.appendLeft(insertPos, ` __children={() => (<>${children}</>)}`)
	}
	if (templates.length > 0) {
		s.prepend(`import { template as _template } from "@synergy-js/altera";\n${templates.join("\n")}\n`)
	}
	return {
		code: s.toString(),
		map: s.generateMap({
			source: id,
			file: id,
			includeContent: true,
			hires: true,
		}),
	}
}
