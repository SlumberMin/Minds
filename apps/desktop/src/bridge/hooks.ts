/**
 * Lifecycle hook specs, as the renderer edits them.
 *
 * Execution is not here: the host runs a hook once, when an approval answer
 * could actually allow something (ADR-0012). Shapes mirror
 * `crates/runtime/src/hooks.rs`.
 */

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

export interface HookSpec {
	id: string;
	event: HookEvent;
	matcher?: string;
	command: string;
	timeoutS: number;
	statusMessage?: string;
}

/** One configured script, or null when any field is missing or mistyped. */
export function parseHookSpec(value: unknown): HookSpec | null {
	if (typeof value !== "object" || value === null) return null;
	const record = value as Record<string, unknown>;
	if (typeof record.id !== "string" || typeof record.command !== "string") return null;
	if (typeof record.event !== "string" || !isEvent(record.event)) return null;
	if (typeof record.timeoutS !== "number" || !Number.isFinite(record.timeoutS)) return null;
	const matcher = record.matcher;
	const statusMessage = record.statusMessage;
	return {
		id: record.id,
		event: record.event,
		command: record.command,
		timeoutS: record.timeoutS,
		...(typeof matcher === "string" ? { matcher } : {}),
		...(typeof statusMessage === "string" ? { statusMessage } : {}),
	};
}

export function isEvent(value: unknown): value is HookEvent {
	return typeof value === "string" && (HOOK_EVENTS as readonly string[]).includes(value);
}
