import { useMemo, useState } from "react";
import type { ConversationMessage, TurnEntry } from "./conversation-state";
import { buildTimeline, type TimelineTurn } from "./timeline";
import type { ToolCallEntry } from "./tool-call-state";

/** The page boundary is a whole question, never part of its activity. */
export const MESSAGE_WINDOW_STEP = 50;

export function windowOf<T>(
	items: readonly T[],
	visible: number,
): { window: readonly T[]; hidden: number } {
	const cutoff = Math.max(0, items.length - visible);
	return { window: items.slice(cutoff), hidden: cutoff };
}

export interface TimelineWindow {
	blocks: readonly TimelineTurn[];
	hidden: number;
	expand: () => void;
}

export function useTimelineWindow(
	messages: readonly ConversationMessage[],
	toolCalls: readonly ToolCallEntry[],
	turns: readonly TurnEntry[],
	sessionKey: string | null,
): TimelineWindow {
	const blocks = useMemo(
		() => buildTimeline(messages, toolCalls, turns),
		[messages, toolCalls, turns],
	);
	const first = blocks[0]?.key;
	// Anchor the start of the loaded history. Appending a turn must not evict
	// the one being read. Reset on session switch or the first disk snapshot.
	const initial = { sessionKey, first, hidden: Math.max(0, blocks.length - MESSAGE_WINDOW_STEP) };
	const [page, setPage] = useState(initial);
	if (page.sessionKey !== sessionKey || page.first !== first) setPage(initial);

	const visible = Math.max(MESSAGE_WINDOW_STEP, blocks.length - page.hidden);
	return useMemo(() => {
		const { window, hidden } = windowOf(blocks, visible);
		return {
			blocks: window,
			hidden,
			expand: () =>
				setPage((current) => ({
					...current,
					hidden: Math.max(0, current.hidden - MESSAGE_WINDOW_STEP),
				})),
		};
	}, [blocks, visible]);
}
