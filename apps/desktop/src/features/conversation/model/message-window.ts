import { useMemo, useState } from "react";
import type { ConversationMessage, TurnEntry } from "./conversation-state";
import { groupIntoTurns, orderItems, type TimelineTurn } from "./timeline";
import type { ToolCallEntry } from "./tool-call-state";

/** How many rows render before the user asks for more. */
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

export interface TimelineWindow {
	/** The trailing turns to render, already grouped. */
	blocks: readonly TimelineTurn[];
	/** How many rows the window hides. */
	hidden: number;
	/** Grow the window by one step. */
	expand: () => void;
}

/**
 * Windowed transcript state.
 *
 * The window is taken over the merged stream, not over each list separately:
 * a window that cut messages and tool calls independently would drop a tool
 * call whose message is still on screen. Grouping happens after the cut, so a
 * turn the window starts in the middle of still renders as one block.
 *
 * The window resets when the session changes: a freshly opened session starts
 * from its tail again, exactly like the follow-scroll does.
 */
export function useTimelineWindow(
	messages: readonly ConversationMessage[],
	toolCalls: readonly ToolCallEntry[],
	turns: readonly TurnEntry[],
	sessionKey: string | null,
): TimelineWindow {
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
		const { window, hidden } = windowOf(orderItems(messages, toolCalls), visible);
		return {
			blocks: groupIntoTurns(window, turns),
			hidden,
			expand: () => setVisible((count) => count + MESSAGE_WINDOW_STEP),
		};
	}, [messages, toolCalls, turns, visible]);
}
