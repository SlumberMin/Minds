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
	/**
	 * Number of times this tool call has been retried.
	 *
	 * When a tool call fails with a transient error, the runtime may retry it.
	 * This counter tracks how many retries have occurred, so the UI can show
	 * "retrying (attempt 2/3)" instead of just "failed".
	 */
	retryCount: number;
	/**
	 * Last activity timestamp for timeout detection.
	 *
	 * Updated on every event for this call. If the call has been running for
	 * too long without activity, the UI can show a timeout warning.
	 */
	lastActivityAt: number | null;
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
					retryCount: 0,
					lastActivityAt: stamp,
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
		// Set by the ui-requested reducer arm when an approval binds to this
		// call; cleared once the call finishes either way.
		pendingRequestId: event.phase === "finished" ? null : existing.pendingRequestId,
		retryCount: existing.retryCount,
		lastActivityAt: stamp ?? existing.lastActivityAt,
	};

	if (index >= 0) {
		const next = toolCalls.slice();
		next[index] = updated;
		return next;
	}
	return [...toolCalls, updated];
}

/**
 * Link an approval request onto its tool call entry, so the row can show the
 * waiting state and point at the card. No-op when nothing matches.
 */
export function bindApprovalRequest(
	toolCalls: readonly ToolCallEntry[],
	callId: string,
	requestId: string,
): ToolCallEntry[] {
	return toolCalls.map((call) =>
		call.id === callId ? { ...call, pendingRequestId: requestId } : call,
	);
}

/** Default timeout for tool calls: 5 minutes. */
export const TOOL_CALL_TIMEOUT_MS = 5 * 60 * 1000;

/**
 * Check if a tool call has timed out.
 *
 * A call is considered timed out if it has been running for longer than
 * TOOL_CALL_TIMEOUT_MS without any activity (output or phase change).
 */
export function isTimedOut(call: ToolCallEntry, now: number): boolean {
	if (call.phase === "finished") return false;
	if (call.lastActivityAt === null) return false;
	return now - call.lastActivityAt > TOOL_CALL_TIMEOUT_MS;
}

/**
 * Get a human-readable status for a tool call.
 *
 * Returns one of: "running", "waiting", "finished", "failed", "timed-out".
 */
export function toolCallStatus(
	call: ToolCallEntry,
	now: number,
): "running" | "waiting" | "finished" | "failed" | "timed-out" {
	if (call.phase === "finished") {
		return call.error !== null || (call.exitCode ?? 0) !== 0 ? "failed" : "finished";
	}
	if (call.phase === "requires-action") return "waiting";
	if (isTimedOut(call, now)) return "timed-out";
	return "running";
}
