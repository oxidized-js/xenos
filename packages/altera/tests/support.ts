export const textContents = (elements: NodeListOf<Element>): Array<string | null> =>
	Array.from(elements, (element) => element.textContent)