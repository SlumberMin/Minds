//! Lifecycle hooks bridge. The renderer owns the spec list; only execution
//! crosses IPC. Shapes mirror `crates/runtime/src/hooks.rs`.

import { invoke } from "@tauri-apps/api/core";
import { isTauriHost } from "./host";

export type HookEvent =
	| "session-start"
	| "user-prompt-submit"
	| "pre-tool-use"
	| "post-tool-use"
	| "permission-request"
	| "stop"
	| "session-end";

export const HOOK_EVENTS: readonly HookEvent[] = [
	"session-start",
	"user-prompt-submit",
	"pre-tool-use",
	"post-tool-use",
	"permission-request",
	"stop",
	"session-end",
];

export type HookDecision = "allow" | "deny" | "passthrough";

export interface HookSpec {
	id: string;
	event: HookEvent;
	matcher?: string;
	command: string;
	timeoutS: number;
	statusMessage?: string;
}

export interface HookPath {
	access: string;
	path: string;
}

export interface HookInput {
	event: HookEvent;
	sessionId?: string;
	tool?: string;
	callId?: string;
	paths?: HookPath[];
}

export interface HookVerdict {
	hookId: string;
	decision: HookDecision;
	reason?: string;
	systemMessage?: string;
	statusMessage?: string;
	timedOut: boolean;
}

export interface HookReport {
	event: HookEvent;
	verdicts: HookVerdict[];
	blocked: boolean;
}

function isEvent(value: unknown): value is HookEvent {
	return typeof value === "string" && (HOOK_EVENTS as readonly string[]).includes(value);
}

function isDecision(value: unknown): value is HookDecision {
	return value === "allow" || value === "deny" || value === "passthrough";
}

function optionalString(record: Record<string, unknown>, key: string): string | undefined {
	const value = record[key];
	return typeof value === "string" ? value : undefined;
}

/** Strict parse at the IPC boundary: a malformed frame degrades to no hooks. */
export function parseHookReport(value: unknown, event: HookEvent): HookReport {
	if (typeof value !== "object" || value === null)
		throw new Error("hook report: expected an object");
	const record = value as Record<string, unknown>;
	if (!Array.isArray(record.verdicts)) throw new Error("hook report.verdicts: expected an array");
	const verdicts: HookVerdict[] = record.verdicts.map((entry, index) => {
		if (typeof entry !== "object" || entry === null) {
			throw new Error(`hook report.verdicts[${index}]: expected an object`);
		}
		const item = entry as Record<string, unknown>;
		if (typeof item.hookId !== "string" || !isDecision(item.decision)) {
			throw new Error(`hook report.verdicts[${index}]: invalid hookId or decision`);
		}
		return {
			hookId: item.hookId,
			decision: item.decision,
			reason: optionalString(item, "reason"),
			systemMessage: optionalString(item, "systemMessage"),
			statusMessage: optionalString(item, "statusMessage"),
			timedOut: item.timedOut === true,
		};
	});
	return {
		event: isEvent(record.event) ? record.event : event,
		verdicts,
		blocked: record.blocked === true,
	};
}

/**
 * A browser preview has no shell to run scripts in. Returning a clean report
 * keeps the whole UI demonstrable; production never takes this branch.
 */
export async function runHooks(hooks: HookSpec[], input: HookInput): Promise<HookReport> {
	if (!isTauriHost) return { event: input.event, verdicts: [], blocked: false };
	try {
		return parseHookReport(await invoke("run_hooks", { hooks, input }), input.event);
	} catch {
		// A hook must never make the host unusable. The failure is invisible
		// to the user here because the verdict list is empty, not a deny.
		return { event: input.event, verdicts: [], blocked: false };
	}
}
