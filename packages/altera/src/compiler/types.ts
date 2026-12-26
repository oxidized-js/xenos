export interface JsxNode {
	type: string
	start: number
	end: number
	name?: JsxNode | string
	value?: JsxNode | string | null
	expression?: JsxNode
	expressions?: JsxNode[]
	argument?: JsxNode
	attributes?: JsxNode[]
	children?: JsxNode[]
	openingElement?: JsxNode
	selfClosing?: boolean
	namespace?: { name: string }
}

export interface State {
	componentChildren: { start: number; end: number; insertPos: number }[]
}

