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
	SlashCommand,
	ToolCallEvent,
	TurnStatus,
	UiRequest,
	UiRequestId,
	UsageReport,
} from "@minds/runtime-contract";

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
}

export interface ToolCallEntry {
	id: string;
	tool: string;
	phase: "started" | "updated" | "finished";
	output: string;
	exitCode: number | null;
	error: string | null;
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
	/**
	 * Subagents the runtime has spawned, keyed by id.
	 *
	 * A subagent runs in its own conversation, so it cannot be folded into the
	 * message list: the user needs to see that work is happening elsewhere
	 * without its messages appearing as if the main agent had said them.
	 */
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
	model: { provider: string; modelId: string; modelName: string } | null;
}

/** One finished turn's usage, kept for the usage trend chart. */
export interface TurnUsage {
	inputTokens: number;
	outputTokens: number;
	cacheReadTokens: number;
	cacheWriteTokens: number;
	totalTokens: number;
	cost: number;
}

/** Session totals, kept separate from any single turn's report. */
export interface UsageTotals {
	turns: number;
	inputTokens: number;
	outputTokens: number;
	cacheReadTokens: number;
	cacheWriteTokens: number;
	totalTokens: number;
	cost: number;
	/** One entry per finished turn, in arrival order. */
	history: TurnUsage[];
}

const NO_USAGE: UsageTotals = {
	turns: 0,
	inputTokens: 0,
	outputTokens: 0,
	cacheReadTokens: 0,
	cacheWriteTokens: 0,
	totalTokens: 0,
	cost: 0,
	history: [],
};

/** Add one turn's report to the running totals. */
export function addUsage(totals: UsageTotals, report: UsageReport): UsageTotals {
	return {
		turns: totals.turns + 1,
		inputTokens: totals.inputTokens + report.inputTokens,
		outputTokens: totals.outputTokens + report.outputTokens,
		cacheReadTokens: totals.cacheReadTokens + report.cacheReadTokens,
		cacheWriteTokens: totals.cacheWriteTokens + report.cacheWriteTokens,
		totalTokens: totals.totalTokens + report.totalTokens,
		cost: totals.cost + report.cost.total,
		history: [
			...totals.history,
			{
				inputTokens: report.inputTokens,
				outputTokens: report.outputTokens,
				cacheReadTokens: report.cacheReadTokens,
				cacheWriteTokens: report.cacheWriteTokens,
				totalTokens: report.totalTokens,
				cost: report.cost.total,
			},
		],
	};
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
};

function updateMessage(
	messages: ConversationMessage[],
	messageId: string,
	role: ConversationMessage["role"],
	patch: Extract<RuntimeEvent, { type: "message-updated" }>["patch"],
): ConversationMessage[] {
	const index = messages.findIndex((message) => message.id === messageId);
	const existing: ConversationMessage =
		index >= 0
			? (messages[index] as ConversationMessage)
			: { id: messageId, role, text: "", reasoning: "", status: "streaming" };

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

function updateToolCall(toolCalls: ToolCallEntry[], event: ToolCallEvent): ToolCallEntry[] {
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
				};

	const updated: ToolCallEntry = {
		...existing,
		tool: event.tool || existing.tool,
		phase: event.phase,
		output:
			event.output === undefined
				? existing.output
				: event.phase === "finished"
					? event.output
					: existing.output + event.output,
		exitCode: event.exitCode === undefined ? existing.exitCode : event.exitCode,
		error: event.error === undefined ? existing.error : event.error,
	};

	if (index >= 0) {
		const next = toolCalls.slice();
		next[index] = updated;
		return next;
	}
	return [...toolCalls, updated];
}

/** Does this event end the current turn's "busy" phase? */
function phaseAfterTurn(phase: ConversationPhase, status: TurnStatus): ConversationPhase {
	if (status === "failed") return "failed";
	return phase === "awaiting-input" ? phase : "settled";
}

export function reduceConversation(
	state: ConversationState,
	event: RuntimeEvent,
): ConversationState {
	switch (event.type) {
		case "bound":
			return { ...state, phase: "ready", sessionTitle: event.session.title };
		case "model-changed":
			return {
				...state,
				model: {
					provider: event.provider,
					modelId: event.modelId,
					modelName: event.modelName,
				},
			};
		case "commands-available":
			// The catalog changes rarely; keeping it in state means the menu can
			// open without another runtime round trip.
			return { ...state, slashCommands: event.commands };
		case "turn-started":
			return { ...state, phase: "streaming", lastTurnStatus: null };
		case "message-updated":
			return {
				...state,
				messages: updateMessage(state.messages, event.messageId, event.role, event.patch),
			};
		case "tool-call":
			return { ...state, toolCalls: updateToolCall(state.toolCalls, event.event) };
		case "ui-requested":
			return {
				...state,
				phase: "awaiting-input",
				pendingRequests: [
					...state.pendingRequests.filter(
						(request) => request.requestId !== event.request.requestId,
					),
					event.request,
				],
			};
		case "turn-yielded":
			return {
				...state,
				phase: phaseAfterTurn(state.phase, event.status),
				lastTurnStatus: event.status,
				usage: event.usage ? addUsage(state.usage, event.usage) : state.usage,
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
