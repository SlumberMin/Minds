import type { TurnStatus } from "@minds/runtime-contract";
import type { ConversationMessage, TurnEntry } from "./conversation-state";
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
