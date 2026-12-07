/**
 * Event scripts: the fixture format shared by the TS in-memory runtime and the
 * Rust synthetic adapter. A script contains only Minds domain events — never
 * adapter wire format — so the same file drives component tests, the desktop
 * demo runtime, and the contract tests against a real runtime.
 *
 * See docs/architecture/runtime-adapter.md §3.6.
 */

import type { HostCommand, RuntimeDescriptor, RuntimeEvent } from "./domain";
import type { JsonValue } from "./json";

export type ExpectMatch =
	| { kind: "prompt"; textContains: string | null }
	| { kind: "steer"; textContains: string | null }
	| { kind: "abort" }
	| { kind: "answer-ui"; requestId: string | null }
	| { kind: "switch-model"; modelId: string | null };

export type ScriptStep =
	/** Wait for the host to submit a matching command before continuing. */
	| { kind: "expect"; match: ExpectMatch }
	/** Pause the timeline. Replay tests may use a virtual clock and skip it. */
	| { kind: "delay"; ms: number }
	/** Emit a domain event. */
	| { kind: "emit"; event: RuntimeEvent }
	/** Inject a failure: crash the runtime, hang, or emit an unparseable frame. */
	| { kind: "fault"; fault: ScriptFault };

export type ScriptFault = "crash" | "hang" | "unknown-event";

export interface EventScript {
	name: string;
	description: string;
	/** Facts about the synthetic runtime this script pretends to be. */
	runtime: RuntimeDescriptor;
	steps: ScriptStep[];
}

export function emptyCapabilities(): RuntimeDescriptor["capabilities"] {
	return {
		streaming: true,
		toolCalls: true,
		interrupt: true,
		uiRequests: true,
		approvals: true,
		sessionList: false,
		subagents: false,
		modelSwitch: false,
	};
}

/** Does `command` satisfy the step's expectation? Pure, used by both replays. */
export function matchesCommand(match: ExpectMatch, command: HostCommand): boolean {
	switch (match.kind) {
		case "prompt":
			return (
				command.kind === "prompt" &&
				(match.textContains === null || command.text.includes(match.textContains))
			);
		case "steer":
			return (
				command.kind === "steer" &&
				(match.textContains === null || command.text.includes(match.textContains))
			);
		case "abort":
			return command.kind === "abort";
		case "answer-ui":
			return (
				command.kind === "answer-ui" &&
				(match.requestId === null || command.answer.requestId === match.requestId)
			);
		case "switch-model":
			return (
				command.kind === "switch-model" &&
				(match.modelId === null || command.modelId === match.modelId)
			);
	}
}

/** Payload of an unknown-event fault; kept here so both replays agree. */
export const UNKNOWN_EVENT_PAYLOAD: JsonValue = {
	note: "unrecognised frame from synthetic runtime",
};
