import type { ConversationState } from "./conversation-state";

// An interrupted tool in a finished turn is history.
export function sessionIdle(state: ConversationState): boolean {
	return (
		(state.phase === "ready" || state.phase === "settled") &&
		state.pendingRequests.length === 0 &&
		state.currentTurnId === null &&
		!state.subagents.some((agent) => !agent.finished) &&
		!state.toolCalls.some(
			(tool) =>
				tool.phase !== "finished" &&
				!state.turns.some((turn) => turn.id === tool.turnId && turn.status !== null),
		)
	);
}
