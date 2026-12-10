/**
 * One tool call, and how a runtime event folds into the list of them.
 *
 * Kept apart from the conversation reducer so that file stays a reducer of the
 * whole view-model instead of also owning one entry type's merge rules.
 */
import type { JsonValue, ToolCallEvent } from "@minds/runtime-contract";

export interface ToolCallEntry {
	id: string;
	tool: string;
	phase: "started" | "updated" | "requires-action" | "finished";
	output: string;
	exitCode: number | null;
	error: string | null;
	/**
	 * The arguments the runtime reported, kept verbatim.
	 *
	 * Without them the row can only say "Read" — not which file. The value is
	 * whatever the runtime sent; it is shown as a target summary, never parsed
	 * for meaning.
	 */
	input: JsonValue | null;
	/**
	 * Host-observed timestamps.
	 *
	 * The runtime does not report timing, so these are measured by the host
	 * that received the events. They are labelled as observed in the UI, and
	 * `null` means "not observed" rather than "zero".
	 */
	startedAt: number | null;
	finishedAt: number | null;
	/** The turn this call belongs to; `null` until the runtime names one. */
	turnId: string | null;
	/**
	 * Arrival order, unique across the whole transcript.
	 *
	 * Messages and tool calls are kept in two lists, so this is the only thing
	 * that can put them back into one readable order.
	 */
	seq: number;
	/**
	 * The approval request id, when this tool call is waiting for user action.
	 *
	 * Links the tool call to its pending approval in the UI, so the row can
	 * show a "waiting for approval" state and navigate to the approval card.
	 */
	pendingRequestId: string | null;
}

/**
 * Fold one tool-call event into the list.
 *
 * `now` is 0 when the caller did not supply a clock — the fold stays pure, and
 * an unmeasured call simply has no timing to show. `turnId` and `seq` are only
 * used the first time a call is seen; later events update the call in place and
 * must not move it.
 */
export function updateToolCall(
	toolCalls: ToolCallEntry[],
	event: ToolCallEvent,
	now: number,
	turnId: string | null,
	seq: number,
): ToolCallEntry[] {
	const stamp = now > 0 ? now : null;
	const index = toolCalls.findIndex((call) => call.id === event.callId);
	const existing: ToolCallEntry =
		index >= 0
			? (toolCalls[index] as ToolCallEntry)
			: {
					id: event.callId,
					tool: event.tool,
					phase: event.phase,
					output: "",
					exitCode: null,
					error: null,
					input: event.input ?? null,
					startedAt: event.phase === "started" ? stamp : null,
					finishedAt: null,
					turnId,
					seq,
					pendingRequestId: null,
				};

	const updated: ToolCallEntry = {
		...existing,
		tool: event.tool || existing.tool,
		phase: event.phase,
		input: event.input === undefined ? existing.input : event.input,
		output:
			event.output === undefined
				? existing.output
				: event.phase === "finished"
					? event.output
					: existing.output + event.output,
		exitCode: event.exitCode === undefined ? existing.exitCode : event.exitCode,
		error: event.error === undefined ? existing.error : event.error,
		startedAt: existing.startedAt ?? (event.phase === "started" ? stamp : null),
		finishedAt: event.phase === "finished" ? stamp : existing.finishedAt,
		pendingRequestId:
			event.phase === "requires-action" ? existing.pendingRequestId : existing.pendingRequestId,
	};

	if (index >= 0) {
		const next = toolCalls.slice();
		next[index] = updated;
		return next;
	}
	return [...toolCalls, updated];
}
