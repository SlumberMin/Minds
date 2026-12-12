/**
 * Event-sequence normalisation for contract tests.
 *
 * Two implementations of the same runtime (Rust synthetic adapter vs. TS replay
 * port, later a real adapter) must produce equivalent domain event sequences.
 * Comparing raw events would fail on identifier values and batching, so both
 * sides normalise first: ids are renumbered by first appearance, text deltas are
 * concatenated per message, and no timestamps survive into the domain model.
 *
 * See docs/architecture/implementation-notes.md §6.
 */
import type { RuntimeEvent } from "./domain";

interface NormaliseState {
	ids: Map<string, string>;
	counter: number;
}

function normaliseId(state: NormaliseState, id: string): string {
	const existing = state.ids.get(id);
	if (existing) return existing;
	state.counter += 1;
	const mapped = `id-${state.counter}`;
	state.ids.set(id, mapped);
	return mapped;
}

/**
 * Collapse consecutive `message-updated` patches for the same message into one
 * event carrying the full text, and renumber every identifier by first use.
 * `unknown` payloads are preserved verbatim (they are already opaque).
 */
export function normaliseEvents(events: readonly RuntimeEvent[]): RuntimeEvent[] {
	const state: NormaliseState = { ids: new Map(), counter: 0 };
	const output: RuntimeEvent[] = [];
	const openMessages = new Map<string, Extract<RuntimeEvent, { type: "message-updated" }>>();

	for (const event of events) {
		switch (event.type) {
			case "bound":
				output.push({
					type: "bound",
					session: {
						sessionId: normaliseId(state, event.session.sessionId),
						cwd: event.session.cwd,
						title: event.session.title,
					},
				});
				break;
			case "turn-started":
				output.push({ type: "turn-started", turnId: normaliseId(state, event.turnId) });
				break;
			case "turn-yielded":
				output.push({
					type: "turn-yielded",
					turnId: normaliseId(state, event.turnId),
					status: event.status,
					// Usage is compared as-is: it is measured, not generated.
					usage: event.usage,
				});
				break;
			case "message-updated": {
				const messageId = normaliseId(state, event.messageId);
				const open = openMessages.get(messageId);
				// Only merge into the immediately preceding output event:
				// patches separated by other events (a tool call, a yield)
				// are distinct points in the sequence and must stay distinct.
				if (open && open.role === event.role && output[output.length - 1] === open) {
					open.patch = mergePatches(open.patch, event.patch);
					break;
				}
				const fresh: Extract<RuntimeEvent, { type: "message-updated" }> = {
					type: "message-updated",
					messageId,
					role: event.role,
					patch: { ...event.patch },
				};
				openMessages.set(messageId, fresh);
				output.push(fresh);
				break;
			}
			case "tool-call":
				output.push({
					type: "tool-call",
					event: { ...event.event, callId: normaliseId(state, event.event.callId) },
				});
				break;
			case "ui-requested": {
				const request = event.request;
				output.push({
					type: "ui-requested",
					request:
						request.kind === "approval"
							? {
									...request,
									requestId: normaliseId(state, request.requestId),
									callId: request.callId ? normaliseId(state, request.callId) : null,
								}
							: { ...request, requestId: normaliseId(state, request.requestId) },
				});
				break;
			}
			case "subagent":
				output.push({
					type: "subagent",
					event: { ...event.event, subagentId: normaliseId(state, event.event.subagentId) },
				});
				break;
			case "notice":
				output.push({ type: "notice", notice: { ...event.notice } });
				break;
			case "model-changed":
				// Model identity is content, not a generated id: compare as-is.
				output.push({
					type: "model-changed",
					provider: event.provider,
					modelId: event.modelId,
					modelName: event.modelName,
					thinkingLevel: event.thinkingLevel,
					thinkingLevels: [...event.thinkingLevels],
				});
				break;
			case "commands-available":
				output.push({
					type: "commands-available",
					commands: event.commands.map((command) => ({ ...command })),
				});
				break;
			case "session-settled":
			case "stopped":
			case "unknown":
				output.push(event);
				break;
		}
	}

	return output;
}

function mergePatches(
	left: Extract<RuntimeEvent, { type: "message-updated" }>["patch"],
	right: Extract<RuntimeEvent, { type: "message-updated" }>["patch"],
): Extract<RuntimeEvent, { type: "message-updated" }>["patch"] {
	const merged = { ...left };
	if (right.replaceText !== undefined) {
		merged.replaceText = right.replaceText;
		merged.appendText = undefined;
	}
	if (right.appendText !== undefined) {
		merged.appendText = (merged.appendText ?? "") + right.appendText;
	}
	if (right.appendReasoning !== undefined) {
		merged.appendReasoning = (merged.appendReasoning ?? "") + right.appendReasoning;
	}
	if (right.status !== undefined) merged.status = right.status;
	return merged;
}
