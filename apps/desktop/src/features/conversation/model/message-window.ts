import { useMemo, useState } from "react";

/** How many messages/tool calls render before the user asks for more. */
export const MESSAGE_WINDOW_STEP = 50;

/**
 * The trailing slice of a list, plus how many items the slice hides.
 *
 * A long session renders hundreds of Markdown-heavy messages; only the tail is
 * ever on screen. Rendering the whole transcript costs every stream patch a
 * full pass over DOM the user cannot see, so the view renders a window and
 * grows it on demand — no virtualization library, just a slice.
 */
export function windowOf<T>(
	items: readonly T[],
	visible: number,
): { window: readonly T[]; hidden: number } {
	const cutoff = Math.max(0, items.length - visible);
	return { window: items.slice(cutoff), hidden: cutoff };
}

export interface MessageWindow<M, T> {
	/** The trailing slice of messages to render. */
	messages: readonly M[];
	/** The trailing slice of tool calls to render. */
	toolCalls: readonly T[];
	/** Combined count of items both slices hide. */
	hidden: number;
	/** Grow both slices by one step. */
	expand: () => void;
}

/**
 * Windowed transcript state. The window resets when the session changes: a
 * freshly opened session starts from its tail again, exactly like the
 * follow-scroll does.
 */
export function useMessageWindow<M, T>(
	messages: readonly M[],
	toolCalls: readonly T[],
	sessionKey: string | null,
): MessageWindow<M, T> {
	const [visible, setVisible] = useState(MESSAGE_WINDOW_STEP);
	// Reset on session change by adjusting state during render — React's own
	// pattern for "derived reset", which avoids an effect and its dependency
	// lint.
	const [lastKey, setLastKey] = useState(sessionKey);
	if (sessionKey !== lastKey) {
		setLastKey(sessionKey);
		setVisible(MESSAGE_WINDOW_STEP);
	}

	return useMemo(() => {
		const messagesWindow = windowOf(messages, visible);
		const toolCallsWindow = windowOf(toolCalls, visible);
		return {
			messages: messagesWindow.window,
			toolCalls: toolCallsWindow.window,
			hidden: messagesWindow.hidden + toolCallsWindow.hidden,
			expand: () => setVisible((count) => count + MESSAGE_WINDOW_STEP),
		};
	}, [messages, toolCalls, visible]);
}
