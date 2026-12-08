import type { UiRequest } from "@minds/runtime-contract";

/**
 * Which requests get a modal instead of a card in the side panel.
 *
 * An approval is a one-click decision and belongs where the user is already
 * looking. A secret, an editor, a form and a browser login need focus, privacy
 * or a keyboard — a side panel that scrolls away is the wrong surface for them
 * (design doc §6.3).
 */
export function needsModal(request: UiRequest): boolean {
	switch (request.kind) {
		case "input":
			return request.secret;
		case "editor":
		case "form":
		case "open-url":
			return true;
		default:
			return false;
	}
}

/** Is the user typing right now? A modal must not take the keyboard from them. */
export function isTyping(element: Element | null): boolean {
	if (!(element instanceof HTMLElement)) return false;
	if (element.isContentEditable) return true;
	const tag = element.tagName;
	return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
}
