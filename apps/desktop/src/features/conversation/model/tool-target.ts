import type { JsonValue } from "@minds/runtime-contract";

/**
 * The target of a tool call, as a single short line.
 *
 * A tool row that only says "Read" is unreadable: the user wants to know
 * *what* was touched. The runtime's arguments differ per tool, so the keys
 * below are the ones that actually carry the target — file paths first, then
 * commands, then URLs.
 *
 * This never interprets the arguments beyond picking a string to show. A
 * payload with none of these keys yields `null`, and the UI shows no target at
 * all rather than guessing.
 */

/** Keys that hold one path, most specific first. */
const PATH_KEYS = ["path", "file_path", "file", "filename", "notebook_path"] as const;
/** Keys that hold a list of paths. */
const PATH_LIST_KEYS = ["paths", "files"] as const;
/** Keys that hold a shell command. */
const COMMAND_KEYS = ["command", "cmd", "script"] as const;
/** Keys that hold a URL. */
const URL_KEYS = ["url", "uri"] as const;

function isRecord(value: JsonValue | null): value is { [key: string]: JsonValue } {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function firstString(record: { [key: string]: JsonValue }, keys: readonly string[]): string | null {
	for (const key of keys) {
		const value = record[key];
		if (typeof value === "string" && value.trim().length > 0) return value.trim();
	}
	return null;
}

function firstPathFromList(
	record: { [key: string]: JsonValue },
	keys: readonly string[],
): string | null {
	for (const key of keys) {
		const value = record[key];
		if (!Array.isArray(value)) continue;
		for (const item of value) {
			if (typeof item === "string" && item.trim().length > 0) return item.trim();
			if (isRecord(item)) {
				const nested = firstString(item, PATH_KEYS);
				if (nested) return nested;
			}
		}
	}
	return null;
}

/** A short, human-readable target for a tool call, or `null` if there is none. */
export function toolTarget(input: JsonValue | null): string | null {
	if (input === null) return null;
	if (typeof input === "string") return input.trim().length > 0 ? input.trim() : null;
	if (!isRecord(input)) return null;

	const path = firstString(input, PATH_KEYS) ?? firstPathFromList(input, PATH_LIST_KEYS);
	if (path) return path;

	const command = firstString(input, COMMAND_KEYS);
	if (command) return command.length > 80 ? `${command.slice(0, 79)}…` : command;

	const url = firstString(input, URL_KEYS);
	if (url) return url;

	return null;
}

/** A search often targets ".". Prefer its query in the conversation. */
export function activityTarget(input: JsonValue | null): string | null {
	const query = isRecord(input) ? firstString(input, ["pattern", "query", "glob"]) : null;
	return query ?? toolTarget(input);
}

/**
 * Every path the arguments name, in the order they appear.
 *
 * The row shows one target; the expanded view offers the rest, because a call
 * that touches four files should not make the reader open four tool calls to
 * find them. Paths are returned as the runtime wrote them — resolving one
 * against a workspace is the shell's job, not this module's.
 */
export function toolPaths(input: JsonValue | null): string[] {
	if (!isRecord(input)) return [];
	const found: string[] = [];
	for (const key of PATH_KEYS) {
		const value = input[key];
		if (typeof value === "string" && value.trim().length > 0) found.push(value.trim());
	}
	for (const key of PATH_LIST_KEYS) {
		const value = input[key];
		if (!Array.isArray(value)) continue;
		for (const item of value) {
			if (typeof item === "string" && item.trim().length > 0) {
				found.push(item.trim());
				continue;
			}
			if (isRecord(item)) {
				const nested = firstString(item, PATH_KEYS);
				if (nested) found.push(nested);
			}
		}
	}
	return [...new Set(found)];
}

/**
 * How long a call took, in milliseconds, as the host observed it.
 *
 * `null` when the call has not finished or was never timed — the UI then shows
 * no duration at all rather than a misleading zero.
 */
export function toolDuration(startedAt: number | null, finishedAt: number | null): number | null {
	if (startedAt === null || finishedAt === null) return null;
	const delta = finishedAt - startedAt;
	return delta >= 0 ? delta : null;
}

/** `1.2s` / `340ms` — short enough for a row, precise enough to matter. */
export function formatDuration(ms: number): string {
	if (ms < 1000) return `${Math.round(ms)}ms`;
	return `${(ms / 1000).toFixed(1)}s`;
}
