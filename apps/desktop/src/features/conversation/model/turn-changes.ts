import type { TimelineItem } from "./timeline";
import { isFailedCall } from "./timeline";
import type { ToolCallEntry } from "./tool-call-state";
import { toolPaths } from "./tool-target";

/**
 * Tools whose job is to change files. Matched by name only: the runtime
 * reports the tool, and a read must never be listed as a change.
 */
const WRITE_TOOLS = new Set(["write", "edit", "multi_edit", "multiedit", "apply_patch", "patch"]);

export function isWriteTool(tool: string): boolean {
	return WRITE_TOOLS.has(tool.toLowerCase());
}

/** The user's own words that started the turn: the goal the card is checked against. */
export function turnGoal(items: readonly TimelineItem[]): string | null {
	for (const item of items) {
		if (item.kind === "message" && item.message.role === "user") {
			const text = item.message.text.trim();
			return text.length > 0 ? text : null;
		}
	}
	return null;
}

/**
 * Whether an absolute path lies outside the task's directory. Relative paths
 * are the runtime resolving against that directory, so they are inside.
 */
export function outsideScope(path: string, cwd: string | null): boolean {
	if (cwd === null || !/^([a-zA-Z]:[\\/]|\/)/.test(path)) return false;
	const norm = (value: string) => value.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
	const root = norm(cwd);
	const target = norm(path);
	return target !== root && !target.startsWith(`${root}/`);
}

/**
 * The files a turn changed, in first-touched order, without duplicates.
 *
 * Only finished, successful write calls count: a failed or still-running write
 * did not change anything the user can review yet.
 */
export function turnChangedFiles(items: readonly TimelineItem[]): string[] {
	const calls: ToolCallEntry[] = [];
	for (const item of items) {
		if (item.kind === "tool") calls.push(item.call);
		else if (item.kind === "tool-group") calls.push(...item.calls);
	}
	const seen = new Set<string>();
	const files: string[] = [];
	for (const call of calls) {
		if (!isWriteTool(call.tool) || call.phase !== "finished" || isFailedCall(call)) continue;
		for (const path of toolPaths(call.input)) {
			if (seen.has(path)) continue;
			seen.add(path);
			files.push(path);
		}
	}
	return files;
}
