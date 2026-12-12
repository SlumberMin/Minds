/**
 * Conversation view-model reducer.
 *
 * Pure: `(state, event) -> state`. The store below wires it to the runtime
 * port; tests exercise the reducer directly with fixture events, which is why
 * it holds no timers, no async and no global state.
 * See docs/design/README.md §12.5.
 */
import type {
	RuntimeEvent,
	SessionModel,
	SlashCommand,
	TurnStatus,
	UiRequest,
	UiRequestId,
} from "@minds/runtime-contract";
import { bindApprovalRequest, type ToolCallEntry, updateToolCall } from "./tool-call-state";
import { addUsage, NO_USAGE, type TurnUsage, turnUsageOf, type UsageTotals } from "./usage-state";

export type ConversationPhase =
	| "idle"
	| "opening"
	| "ready"
	| "streaming"
	| "awaiting-input"
	| "settled"
	| "failed";

export interface ConversationMessage {
	id: string;
	role: "user" | "assistant" | "system";
	text: string;
	reasoning: string;
	status: "streaming" | "complete" | "error";
	/** The turn this message belongs to; `null` until the runtime names one. */
	turnId: string | null;
	/** Arrival order, unique across the whole transcript. */
	seq: number;
	/** Parent message id for branching; `null` for root messages. */
	parentId: string | null;
}

/**
 * One turn the runtime started, with what the host could observe about it.
 *
 * A turn is the unit a reader thinks in — "what did it do for that question" —
 * so the transcript groups by it instead of showing a flat stream. Timing is
 * host-observed, and `null` means "not measured" rather than zero.
 */
export interface TurnEntry {
	id: string;
	startedAt: number | null;
	finishedAt: number | null;
	status: TurnStatus | null;
	usage: TurnUsage | null;
}

/** One subagent's progress, as far as the host is told. */
export interface SubagentEntry {
	id: string;
	title: string | null;
	status: string | null;
	/** Finished agents stay visible: their result may still be referenced. */
	finished: boolean;
}

export interface NoticeEntry {
	id: number;
	level: "info" | "warning" | "error";
	message: string;
	code: string | null;
}

export interface ConversationState {
	phase: ConversationPhase;
	sessionTitle: string | null;
	messages: ConversationMessage[];
	toolCalls: ToolCallEntry[];
	/** Every turn the runtime started, in order. */
	turns: TurnEntry[];
	/** The turn new items are attributed to, once the runtime has named one. */
	currentTurnId: string | null;
	/** Next arrival order to hand out; shared by messages and tool calls. */
	nextSeq: number;
	/** Subagents the runtime has spawned; kept separate from the message list. */
	subagents: SubagentEntry[];
	pendingRequests: UiRequest[];
	notices: NoticeEntry[];
	lastTurnStatus: TurnStatus | null;
	/** Fatal stop reason; once set the view offers a restart. */
	stopReason: "shutdown" | "crashed" | "restarted" | null;
	error: string | null;
	nextNoticeId: number;
	/** Usage accumulated over the session, one entry per finished turn. */
	usage: UsageTotals;
	/** Slash commands the runtime offers, as last reported. */
	slashCommands: SlashCommand[];
	/** The model this session is using, when the runtime reports one. */
	model: SessionModel | null;
	/** Branch overrides: `messageId -> replacementId` for branch selection. */
	branchOverrides: Map<string, string>;
}

/**
 * Fold one subagent event into the list.
 *
 * `updated` and `finished` may arrive for an agent the host never saw start (a
 * reconnect, or an event dropped under backpressure), so a missing entry is
 * created rather than ignored.
 */
function upsertSubagent(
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

export const initialConversationState: ConversationState = {
	phase: "idle",
	sessionTitle: null,
	messages: [],
	toolCalls: [],
	turns: [],
	currentTurnId: null,
	nextSeq: 1,
	subagents: [],
	pendingRequests: [],
	notices: [],
	lastTurnStatus: null,
	stopReason: null,
	error: null,
	nextNoticeId: 1,
	usage: NO_USAGE,
	slashCommands: [],
	model: null,
	branchOverrides: new Map(),
};

function updateMessage(
	messages: ConversationMessage[],
	messageId: string,
	role: ConversationMessage["role"],
	patch: Extract<RuntimeEvent, { type: "message-updated" }>["patch"],
	turnId: string | null,
	seq: number,
	parentId: string | null,
): ConversationMessage[] {
	const index = messages.findIndex((message) => message.id === messageId);
	const existing: ConversationMessage =
		index >= 0
			? (messages[index] as ConversationMessage)
			: {
					id: messageId,
					role,
					text: "",
					reasoning: "",
					status: "streaming",
					turnId,
					seq,
					parentId,
				};

	let text = existing.text;
	if (patch.replaceText !== undefined) text = patch.replaceText;
	if (patch.appendText !== undefined) text += patch.appendText;

	const reasoning =
		patch.appendReasoning !== undefined
			? existing.reasoning + patch.appendReasoning
			: existing.reasoning;

	const updated: ConversationMessage = {
		...existing,
		text,
		reasoning,
		status: patch.status ?? existing.status,
	};

	if (index >= 0) {
		const next = messages.slice();
		next[index] = updated;
		return next;
	}
	return [...messages, updated];
}

/** Does this event end the current turn's "busy" phase? */
function phaseAfterTurn(phase: ConversationPhase, status: TurnStatus): ConversationPhase {
	if (status === "failed") return "failed";
	return phase === "awaiting-input" ? phase : "settled";
}

/**
 * Attribute items the runtime had not yet placed to the turn that just started.
 *
 * The user's own message is submitted before the runtime announces its turn, so
 * without this the question would hang outside every turn block. Items that
 * already belong to a turn are returned by reference, so memoised rows do not
 * re-render.
 */
function adoptOrphans<T extends { turnId: string | null }>(items: T[], turnId: string): T[] {
	let changed = false;
	const next = items.map((item) => {
		if (item.turnId !== null) return item;
		changed = true;
		return { ...item, turnId };
	});
	return changed ? next : items;
}

/** Record how a turn ended; a yield for an unseen turn creates its entry. */
function closeTurn(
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

/**
 * Fold one runtime event into the state.
 *
 * `now` is the host clock, passed in rather than read: the reducer stays pure
 * and testable, and only the caller that has a real clock can produce timing.
 */
export function reduceConversation(
	state: ConversationState,
	event: RuntimeEvent,
	now = 0,
): ConversationState {
	switch (event.type) {
		case "bound":
			return { ...state, phase: "ready", sessionTitle: event.session.title };
		case "model-changed": {
			const { provider, modelId, modelName, thinkingLevel, thinkingLevels } = event;
			return { ...state, model: { provider, modelId, modelName, thinkingLevel, thinkingLevels } };
		}
		case "commands-available":
			// The catalog changes rarely; keeping it in state means the menu can
			// open without another runtime round trip.
			return { ...state, slashCommands: event.commands };
		case "turn-started":
			return {
				...state,
				phase: "streaming",
				lastTurnStatus: null,
				currentTurnId: event.turnId,
				turns: state.turns.some((turn) => turn.id === event.turnId)
					? state.turns
					: [
							...state.turns,
							{
								id: event.turnId,
								startedAt: now > 0 ? now : null,
								finishedAt: null,
								status: null,
								usage: null,
							},
						],
				messages: adoptOrphans(state.messages, event.turnId),
				toolCalls: adoptOrphans(state.toolCalls, event.turnId),
			};
		case "message-updated": {
			const known = state.messages.some((message) => message.id === event.messageId);
			return {
				...state,
				messages: updateMessage(
					state.messages,
					event.messageId,
					event.role,
					event.patch,
					state.currentTurnId,
					state.nextSeq,
					null,
				),
				nextSeq: known ? state.nextSeq : state.nextSeq + 1,
			};
		}
		case "tool-call": {
			const known = state.toolCalls.some((call) => call.id === event.event.callId);
			return {
				...state,
				toolCalls: updateToolCall(
					state.toolCalls,
					event.event,
					now,
					state.currentTurnId,
					state.nextSeq,
				),
				nextSeq: known ? state.nextSeq : state.nextSeq + 1,
			};
		}
		case "ui-requested": {
			const bound = event.request.kind === "approval" ? event.request.callId : null;
			return {
				...state,
				phase: "awaiting-input",
				pendingRequests: [
					...state.pendingRequests.filter(
						(request) => request.requestId !== event.request.requestId,
					),
					event.request,
				],
				toolCalls:
					bound === null
						? state.toolCalls
						: bindApprovalRequest(state.toolCalls, bound, event.request.requestId),
			};
		}
		case "turn-yielded":
			return {
				...state,
				phase: phaseAfterTurn(state.phase, event.status),
				lastTurnStatus: event.status,
				usage: event.usage ? addUsage(state.usage, event.usage) : state.usage,
				turns: closeTurn(
					state.turns,
					event.turnId,
					event.status,
					event.usage ? turnUsageOf(event.usage) : null,
					now > 0 ? now : null,
				),
			};
		case "session-settled":
			return {
				...state,
				phase: state.pendingRequests.length > 0 ? "awaiting-input" : "settled",
			};
		case "notice":
			return {
				...state,
				notices: [
					...state.notices,
					{
						id: state.nextNoticeId,
						level: event.notice.level,
						message: event.notice.message,
						code: event.notice.code,
					},
				],
				nextNoticeId: state.nextNoticeId + 1,
			};
		case "stopped":
			return { ...state, phase: "failed", stopReason: event.reason };
		case "subagent":
			return { ...state, subagents: upsertSubagent(state.subagents, event.event) };
		case "unknown":
			return {
				...state,
				notices: [
					...state.notices,
					{
						id: state.nextNoticeId,
						level: "warning",
						message: `收到未识别的事件：${event.wireType}`,
						code: "runtime.unknown-event",
					},
				],
				nextNoticeId: state.nextNoticeId + 1,
			};
	}
}

/** Remove a request once the user answered it. */
export function removeRequest(state: ConversationState, requestId: UiRequestId): ConversationState {
	const pendingRequests = state.pendingRequests.filter(
		(request) => request.requestId !== requestId,
	);
	return {
		...state,
		pendingRequests,
		phase:
			pendingRequests.length === 0 && state.phase === "awaiting-input" ? "streaming" : state.phase,
	};
}

/** The single request the inline card currently shows, if any. */
export function currentRequest(state: ConversationState): UiRequest | null {
	return state.pendingRequests[0] ?? null;
}
