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
	sessionId: SessionId;
	/** Working directory the session was opened for, when the runtime reports it. */
	cwd: string | null;
	title: string | null;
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

export type ToolCallPhase = "started" | "updated" | "finished";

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

export interface ApprovalChoice {
	/** Opaque id the runtime expects back. */
	id: string;
	label: string;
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
	| { kind: "select"; requestId: UiRequestId; title: string; choices: string[] }
	| { kind: "confirm"; requestId: UiRequestId; title: string; message: string | null }
	| {
			kind: "input";
			requestId: UiRequestId;
			title: string;
			placeholder: string | null;
			defaultValue: string | null;
	  }
	| { kind: "editor"; requestId: UiRequestId; title: string; initialText: string | null }
	| { kind: "ask"; requestId: UiRequestId; title: string; questions: string[] }
	| { kind: "form"; requestId: UiRequestId; title: string; fields: string[] };

export type UiAnswer =
	| { kind: "choice"; requestId: UiRequestId; value: string }
	| { kind: "confirm"; requestId: UiRequestId; value: boolean }
	| { kind: "text"; requestId: UiRequestId; value: string }
	| { kind: "ask"; requestId: UiRequestId; answers: string[] }
	| { kind: "form"; requestId: UiRequestId; values: Record<string, string> }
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

/** Normalised runtime event. This is the only event shape the UI ever sees. */
export type RuntimeEvent =
	| { type: "bound"; session: SessionRef }
	| { type: "turn-started"; turnId: TurnId }
	| {
			type: "message-updated";
			messageId: MessageId;
			role: MessageRole;
			patch: MessagePatch;
	  }
	| { type: "tool-call"; event: ToolCallEvent }
	| { type: "ui-requested"; request: UiRequest }
	| { type: "turn-yielded"; turnId: TurnId; status: TurnStatus }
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
