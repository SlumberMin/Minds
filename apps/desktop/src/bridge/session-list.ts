import { invoke } from "@tauri-apps/api/core";
import { asNumberField, asRecord, asStringField } from "./parse";

/** Mirror of `SessionSummaryDto` in src-tauri/src/commands/session.rs. */
export interface SessionSummaryDto {
	id: string;
	title: string;
	timestamp: string;
	cwd: string;
	entryCount: number;
	malformedLines: number;
	degraded: boolean;
}

/**
 * List the sessions the runtime has on disk.
 *
 * Read-only: OMP has no session-list command, so the shell scans its session
 * directory. A malformed line is counted, not fatal — `degraded` lets the list
 * show that a session is partly unreadable instead of hiding it.
 */
export async function listSessions(): Promise<SessionSummaryDto[]> {
	const raw = await invoke<unknown>("list_sessions");
	if (!Array.isArray(raw)) {
		throw new Error("session list: expected an array");
	}
	return raw.map((entry, index) => parseSessionSummary(entry, `sessions[${index}]`));
}

function parseSessionSummary(value: unknown, path: string): SessionSummaryDto {
	const record = asRecord(value, path);
	return {
		id: asStringField(record, "id", path),
		title: asStringField(record, "title", path),
		timestamp: asStringField(record, "timestamp", path),
		cwd: asStringField(record, "cwd", path),
		entryCount: asNumberField(record, "entryCount", path),
		malformedLines: asNumberField(record, "malformedLines", path),
		degraded: record.degraded === true,
	};
}
