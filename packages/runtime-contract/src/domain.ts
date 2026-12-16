/**
 * Minds domain model for agent runtimes.
 *
 * These types are runtime-agnostic by construction: no adapter wire names
 * (frame types, method names, protocol fields) may appear here. Adapters
 * normalise their own protocol into these shapes at the boundary.
 * See docs/architecture/runtime-adapter.md.
 */
import type { JsonValue } from "./json";

export type SessionId = string;
export type MessageId = string;
export type ToolCallId = string;
export type TurnId = string;
export type UiRequestId = string;

export type RuntimeKind = "omp" | "custom" | "third-party";

/** Where a runtime binary came from. `synthetic` is the in-repo test runtime. */
export type RuntimeSource = "system" | "managed" | "bundled" | "synthetic";

/** Capability bits are reported by the adapter, never inferred from versions. */
export interface Capabilities {
	streaming: boolean;
	toolCalls: boolean;
	interrupt: boolean;
	uiRequests: boolean;
	approvals: boolean;
	sessionList: boolean;
	subagents: boolean;
	modelSwitch: boolean;
}

export interface RuntimeDescriptor {
	id: string;
	kind: RuntimeKind;
	displayName: string;
	version: string | null;
	source: RuntimeSource;
	capabilities: Capabilities;
}

export interface SessionRef {
	resumeModel?: SessionModel;
	sessionId: SessionId;
	/** New tasks can ask the desktop host to resolve a registered workspace. */
	workspaceId?: string;
	/** Working directory the session was opened for, when the runtime reports it. */
	cwd: string | null;
	title: string | null;
}

/** How far a live session has got, as the transport reports it. */
export type SessionStatus = "starting" | "ready" | "failed" | "stopped";

export interface SessionModel {
	provider: string;
	modelId: string;
	modelName: string;
	/** How hard the model thinks right now; null when there is no selector. */
	thinkingLevel: ThinkingLevel | null;
	/** Every selector the active model accepts, in the runtime's order. */
	thinkingLevels: ThinkingLevel[];
}

/**
 * What a transport knows about a session it holds, without asking the runtime.
 *
 * A session whose binding was broadcast before anything could listen has no
 * event left to wait for; this is how the UI learns what actually happened
 * instead of showing "connecting" forever.
 */
export interface SessionSnapshot {
	sessionId: SessionId;
	runtimeId: string;
	status: SessionStatus;
	/** Last batch sequence the transport emitted for this session. */
	cursor: number;
	/** Oldest sequence still replayable. */
	retainedFrom: number;
	cwd: string | null;
	title: string | null;
	model: SessionModel | null;
}

export type MessageRole = "user" | "assistant" | "system";

/** Incremental patch applied to a single message. Ordering is guaranteed by the pump. */
export interface MessagePatch {
	/** Append plain text to the message body. */
	appendText?: string;
	/** Replace the whole body (used when a runtime rewrites history). */
	replaceText?: string;
	/** Append to the reasoning / thinking channel, when the runtime separates it. */
	appendReasoning?: string;
	/** Terminal status of the message, when known. */
	status?: "streaming" | "complete" | "error";
}

export type ToolCallPhase = "started" | "updated" | "requires-action" | "finished";

export interface ToolCallEvent {
	callId: ToolCallId;
	phase: ToolCallPhase;
	/** Tool name as the runtime reports it. Displayed verbatim, never translated. */
	tool: string;
	input?: JsonValue;
	/** Concatenated textual output, when the runtime exposes it. */
	output?: string;
	exitCode?: number | null;
	error?: string | null;
}

export type Confidence = "exact" | "partial";

export interface PathAccess {
	path: string;
	access: "read" | "write";
}

/** What granting an approval option would allow. */
export type ApprovalIntent = "unknown" | "approve" | "deny";

export interface ApprovalChoice {
	/** Opaque id the runtime expects back. */
	id: string;
	label: string;
	/** Classified by the adapter; absent in older payloads means unknown. */
	intent?: ApprovalIntent;
}

export interface AskQuestion {
	/** Question id the answer must echo back. */
	id: string;
	question: string;
	/** Exact option labels; may be empty for a free-text question. */
	options: string[];
	/** Whether more than one option may be selected. */
	multi: boolean;
	/** Index into `options` of the runtime's recommendation, when it has one. */
	recommended: number | null;
	/** Short heading the runtime suggests for this question. */
	header: string | null;
}

export type UiRequest =
	| {
			kind: "approval";
			requestId: UiRequestId;
			title: string;
			tool: string;
			callId: ToolCallId | null;
			choices: ApprovalChoice[];
			paths: PathAccess[];
			confidence: Confidence;
	  }
	| {
			kind: "select";
			requestId: UiRequestId;
			title: string;
			choices: string[];
			timeoutMs: number | null;
	  }
	| {
			kind: "confirm";
			requestId: UiRequestId;
			title: string;
			message: string | null;
			/** The runtime's own deadline; the host should show it and answer in time. */
			timeoutMs: number | null;
	  }
	| {
			kind: "input";
			requestId: UiRequestId;
			title: string;
			placeholder: string | null;
			defaultValue: string | null;
			/** Mask the typed value: the runtime asked for a secret. */
			secret: boolean;
			timeoutMs: number | null;
	  }
	| {
			kind: "editor";
			requestId: UiRequestId;
			title: string;
			initialText: string | null;
			timeoutMs: number | null;
	  }
	/**
	 * One question per entry. `options` are exact labels the runtime accepts;
	 * `recommended` is an index into them, used when the host times out.
	 * See ADR-0008.
	 */
	| {
			kind: "ask";
			requestId: UiRequestId;
			title: string;
			questions: AskQuestion[];
			timeoutMs: number | null;
	  }
	/**
	 * A complete HTML `<form>`, sent whole by the runtime's `ask` tool and by
	 * extension form dialogs. Answering it requires submitting values that
	 * satisfy the form's own constraints, so a host without a form renderer
	 * must cancel rather than guess (ADR-0008).
	 */
	| {
			kind: "form";
			requestId: UiRequestId;
			title: string;
			html: string;
			timeoutMs: number | null;
	  }
	/**
	 * Send the user to a URL to finish something (an OAuth consent, a device
	 * login) and report back that they are done.
	 *
	 * This is a request, not a notice: the runtime is blocked until it is
	 * answered. Treating it as a notice left the login flow waiting with nothing
	 * on screen to click.
	 */
	| {
			kind: "open-url";
			requestId: UiRequestId;
			url: string;
			/** The shorter loopback address, when the runtime offers one. */
			launchUrl: string | null;
			instructions: string | null;
	  };

/** One `ask` answer: exact option labels plus optional free text. */
export interface AskAnswer {
	id: string;
	selectedOptions: string[];
	customInput: string | null;
}

/** A submitted form control value, as an HTML form would send it. */
export type FormValue = string | number | string[];

export type UiAnswer =
	| { kind: "choice"; requestId: UiRequestId; value: string }
	| { kind: "confirm"; requestId: UiRequestId; value: boolean }
	| { kind: "text"; requestId: UiRequestId; value: string }
	/** One answer per question, in request order. */
	| { kind: "ask"; requestId: UiRequestId; answers: AskAnswer[] }
	/**
	 * Form data keyed by control `name`, shaped as an HTML form submits it: a
	 * string, a number, or a list of strings.
	 */
	| { kind: "form"; requestId: UiRequestId; data: Record<string, FormValue> }
	/** The user finished what an `open-url` request asked for. */
	| { kind: "open-url"; requestId: UiRequestId }
	| { kind: "cancel"; requestId: UiRequestId };

export interface ImageRef {
	/** Data URL or absolute path; the adapter decides what the runtime accepts. */
	source: string;
	mimeType: string | null;
}

export type HostCommand =
	| { kind: "prompt"; text: string; images: ImageRef[] }
	| { kind: "steer"; text: string }
	| { kind: "abort" }
	| { kind: "answer-ui"; answer: UiAnswer }
	| { kind: "switch-model"; provider: string; modelId: string };

export type TurnStatus = "completed" | "aborted" | "failed";

export type StopReason = "shutdown" | "crashed" | "restarted";

export type NoticeLevel = "info" | "warning" | "error";

export interface Notice {
	level: NoticeLevel;
	message: string;
	/** Machine-readable tag for UI grouping; free-form and adapter-owned. */
	code: string | null;
}

export interface SubagentEvent {
	subagentId: string;
	phase: "started" | "updated" | "finished";
	title: string | null;
	status: string | null;
}

/**
 * Token usage and cost for one completed turn.
 *
 * Adapters report what the runtime actually measured. Cache counters are
 * separate from plain input because a cache miss is often the dominant cost —
 * keeping them apart is what makes the attribution useful.
 */
export interface UsageReport {
	inputTokens: number;
	outputTokens: number;
	cacheReadTokens: number | null;
	cacheWriteTokens: number;
	totalTokens: number;
	/** Costs in the provider's currency units, usually USD. */
	cost: {
		input: number;
		output: number;
		cacheRead: number;
		cacheWrite: number;
		total: number;
	};
}

/** One slash command the runtime offers. */
export interface SlashCommand {
	name: string;
	description: string | null;
	/** Argument hint shown beside the name, e.g. `[model]`. */
	argumentHint: string | null;
	aliases: string[];
	/** `builtin`, `skill`, `mcp`, … — where it comes from. */
	source: string;
}

/**
 * How hard a model thinks. `auto` lets the runtime choose, `off` turns thinking
 * off, and the rest are efforts ordered from cheapest to most expensive.
 *
 * A model accepts only some of them: offer exactly what `model-changed` lists in
 * `thinkingLevels`, never the whole set.
 */
export type ThinkingLevel =
	| "auto"
	| "off"
	| "minimal"
	| "low"
	| "medium"
	| "high"
	| "xhigh"
	| "persistent"
	| "max";

/** Every selector the contract accepts, cheapest first. */
export const THINKING_LEVELS: readonly ThinkingLevel[] = [
	"auto",
	"off",
	"minimal",
	"low",
	"medium",
	"high",
	"xhigh",
	"persistent",
	"max",
];

/** Normalised runtime event. This is the only event shape the UI ever sees. */
export type RuntimeEvent =
	| { type: "bound"; session: SessionRef }
	| { type: "commands-available"; commands: SlashCommand[] }
	/** The session's model, whenever the runtime reports it. */
	| {
			type: "model-changed";
			provider: string;
			modelId: string;
			modelName: string;
			/** How hard the model thinks right now; null when there is no selector. */
			thinkingLevel: ThinkingLevel | null;
			/** Every selector the active model accepts, in the runtime's order. */
			thinkingLevels: ThinkingLevel[];
	  }
	| { type: "turn-started"; turnId: TurnId }
	| {
			type: "message-updated";
			messageId: MessageId;
			role: MessageRole;
			patch: MessagePatch;
	  }
	| { type: "tool-call"; event: ToolCallEvent }
	| { type: "ui-requested"; request: UiRequest }
	| { type: "turn-yielded"; turnId: TurnId; status: TurnStatus; usage: UsageReport | null }
	| { type: "session-settled" }
	| { type: "subagent"; event: SubagentEvent }
	| { type: "notice"; notice: Notice }
	| { type: "stopped"; reason: StopReason }
	/**
	 * A frame the adapter did not recognise. Kept as data so the UI can show a
	 * diagnostic instead of crashing; the raw payload never enters components.
	 */
	| { type: "unknown"; wireType: string; payload: JsonValue };

/**
 * A delivered batch of events with a monotonically increasing sequence number.
 *
 * The UI acks a batch once it has rendered it; the Rust pump widens its flush
 * interval while batches go unacked, which is the backpressure signal. Batching
 * is a transport concern, but it is part of the contract because both the
 * renderer and the diagnostic views need the boundary.
 */
export interface RuntimeBatch {
	seq: number;
	events: RuntimeEvent[];
}
