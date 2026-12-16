import type { RuntimeEvent, TurnStatus } from "@minds/runtime-contract";
import type { ConversationMessage, SubagentEntry, TurnEntry } from "./conversation-state";
import type { TurnUsage } from "./usage-state";

/** Record how a turn ended; a yield for an unseen turn creates its entry. */
export function closeTurn(
	turns: TurnEntry[],
	turnId: string,
	status: TurnStatus,
	usage: TurnUsage | null,
	stamp: number | null,
): TurnEntry[] {
	const index = turns.findIndex((turn) => turn.id === turnId);
	if (index === -1) {
		return [...turns, { id: turnId, startedAt: null, finishedAt: stamp, status, usage }];
	}
	const next = turns.slice();
	next[index] = { ...(next[index] as TurnEntry), status, usage, finishedAt: stamp };
	return next;
}

/** Some runtimes finish a turn without a final patch for every message.
 * Retire those carets, keeping earlier answers and explicit errors intact. */
export function finishStreaming(
	messages: ConversationMessage[],
	turnId: string | null,
	failed: boolean,
): ConversationMessage[] {
	return messages.map((message) => {
		if (message.status !== "streaming" || (turnId !== null && message.turnId !== turnId))
			return message;
		return { ...message, status: failed ? "error" : "complete" };
	});
}

/**
 * Fold one subagent event into the list.
 *
 * `updated` and `finished` may arrive for an agent the host never saw start (a
 * reconnect, or an event dropped under backpressure), so a missing entry is
 * created rather than ignored.
 */
export function upsertSubagent(
	current: SubagentEntry[],
	event: Extract<RuntimeEvent, { type: "subagent" }>["event"],
): SubagentEntry[] {
	const index = current.findIndex((entry) => entry.id === event.subagentId);
	const existing = index === -1 ? undefined : current[index];
	const merged: SubagentEntry = {
		id: event.subagentId,
		title: event.title ?? existing?.title ?? null,
		status: event.status ?? existing?.status ?? null,
		finished: event.phase === "finished" || existing?.finished === true,
	};
	if (index === -1) return [...current, merged];
	const next = [...current];
	next[index] = merged;
	return next;
}
