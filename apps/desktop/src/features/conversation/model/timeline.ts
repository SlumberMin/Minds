/**
 * The transcript as a reader sees it.
 *
 * Messages and tool calls live in two lists — one reducer fold per event kind —
 * but nobody reads a transcript as "all messages, then all tool calls". This
 * module puts them back into one ordered stream, cuts it into turns, and folds
 * runs of identical finished tool calls into a single row. Pure, so the rules
 * that decide what a reader sees can be tested without a renderer.
 */
import type { ConversationMessage, TurnEntry } from "./conversation-state";
import type { ToolCallEntry } from "./tool-call-state";

/** One entry of the merged stream, before grouping. */
export type TimelineEntry =
	| { kind: "message"; message: ConversationMessage; seq: number }
	| { kind: "tool"; call: ToolCallEntry; seq: number };

/** What a turn block renders, in order. */
export type TimelineItem =
	| { kind: "message"; message: ConversationMessage }
	| { kind: "tool"; call: ToolCallEntry }
	| {
			kind: "tool-group";
			id: string;
			tool: string;
			calls: ToolCallEntry[];
			/** Sum of the observed durations; `null` when none was measured. */
			durationMs: number | null;
	  };

export interface TimelineTurn {
	/** First entry stays stable when history is prepended or a turn id arrives late. */
	key: string;
	/** `null` for items the runtime never placed inside a turn. */
	turn: TurnEntry | null;
	/** Position among the turns the runtime started, 1-based; 0 when unknown. */
	number: number;
	items: TimelineItem[];
}

/** A call that did not do what it was asked to. */
export function isFailedCall(call: ToolCallEntry): boolean {
	return call.error !== null || (call.exitCode !== null && call.exitCode !== 0);
}

/**
 * Whether a call may be folded into a group row.
 *
 * Two rules from the design: a failure is always visible, and anything still
 * running or waiting for action is never collapsed — a group that hides work
 * in progress reads as a progress bar, and a group that hides a failure reads
 * as success.
 */
export function isGroupable(call: ToolCallEntry): boolean {
	return call.phase === "finished" && call.pendingRequestId === null && !isFailedCall(call);
}

/** Observed duration of one call, or `null` when the host did not measure it. */
export function observedDuration(call: ToolCallEntry): number | null {
	if (call.startedAt === null || call.finishedAt === null) return null;
	return Math.max(0, call.finishedAt - call.startedAt);
}

function sumDuration(calls: readonly ToolCallEntry[]): number | null {
	let total: number | null = null;
	for (const call of calls) {
		const duration = observedDuration(call);
		if (duration === null) continue;
		total = (total ?? 0) + duration;
	}
	return total;
}

/** Merge both lists into one stream, ordered by arrival. */
export function orderItems(
	messages: readonly ConversationMessage[],
	toolCalls: readonly ToolCallEntry[],
): TimelineEntry[] {
	const entries: TimelineEntry[] = [
		...messages.map(
			(message): TimelineEntry => ({
				kind: "message",
				message,
				seq: message.seq,
			}),
		),
		...toolCalls.map((call): TimelineEntry => ({ kind: "tool", call, seq: call.seq })),
	];
	return entries.sort((left, right) => left.seq - right.seq);
}

/** Fold consecutive groupable calls of one tool into a single row. */
function groupItems(entries: readonly TimelineEntry[]): TimelineItem[] {
	const items: TimelineItem[] = [];
	let index = 0;
	while (index < entries.length) {
		const entry = entries[index] as TimelineEntry;
		if (entry.kind === "tool" && isGroupable(entry.call)) {
			let end = index + 1;
			while (end < entries.length) {
				const next = entries[end] as TimelineEntry;
				if (next.kind !== "tool" || next.call.tool !== entry.call.tool) break;
				if (!isGroupable(next.call)) break;
				end++;
			}
			if (end - index >= 2) {
				const calls = entries
					.slice(index, end)
					.map((item) => (item as { call: ToolCallEntry }).call);
				items.push({
					kind: "tool-group",
					id: `group:${entry.call.id}`,
					tool: entry.call.tool,
					calls,
					durationMs: sumDuration(calls),
				});
				index = end;
				continue;
			}
		}
		items.push(
			entry.kind === "message"
				? { kind: "message", message: entry.message }
				: { kind: "tool", call: entry.call },
		);
		index++;
	}
	return items;
}

/**
 * Cut an ordered stream into turn blocks.
 *
 * History may have no turn ids, or share one id after a live turn adopts it.
 * Always start a block at a user message. Only the last block for an id owns
 * its timing, usage and status, so older questions don't appear to be live.
 */
export function groupIntoTurns(
	entries: readonly TimelineEntry[],
	turns: readonly TurnEntry[],
): TimelineTurn[] {
	const known = new Map(turns.map((turn, index) => [turn.id, { turn, number: index + 1 }]));
	const blocks: { key: string; turnId: string | null; entries: TimelineEntry[] }[] = [];
	const owners = new Map<string, string>();
	for (const entry of entries) {
		const turnId = entry.kind === "message" ? entry.message.turnId : entry.call.turnId;
		const last = blocks.at(-1);
		const question = entry.kind === "message" && entry.message.role === "user";
		if (last && last.turnId === turnId && !question) {
			last.entries.push(entry);
			continue;
		}
		const key = entry.kind === "message" ? `message:${entry.message.id}` : `tool:${entry.call.id}`;
		blocks.push({ key, turnId, entries: [entry] });
		if (turnId !== null) owners.set(turnId, key);
	}
	return blocks.map(({ key, turnId, entries }) => {
		const found = turnId !== null && owners.get(turnId) === key ? known.get(turnId) : undefined;
		return {
			key,
			turn: found?.turn ?? null,
			number: found?.number ?? 0,
			items: groupItems(entries),
		};
	});
}

/** The whole transcript, grouped. */
export function buildTimeline(
	messages: readonly ConversationMessage[],
	toolCalls: readonly ToolCallEntry[],
	turns: readonly TurnEntry[],
): TimelineTurn[] {
	return groupIntoTurns(orderItems(messages, toolCalls), turns);
}

/** How many rows a block renders, counting a group as one row. */
export function rowCount(blocks: readonly TimelineTurn[]): number {
	return blocks.reduce((total, block) => total + block.items.length, 0);
}
