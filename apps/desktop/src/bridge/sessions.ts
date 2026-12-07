import {
	parseRuntimeEvent,
	parseUsageReport,
	type RuntimeEvent,
	type UsageReport,
} from "@minds/runtime-contract";
import { invoke } from "@tauri-apps/api/core";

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
	if (typeof value !== "object" || value === null) {
		throw new Error(`${path}: expected an object`);
	}
	const record = value as Record<string, unknown>;
	const text = (key: string): string => {
		const field = record[key];
		if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
		return field;
	};
	const count = (key: string): number => {
		const field = record[key];
		if (typeof field !== "number" || !Number.isFinite(field)) {
			throw new Error(`${path}.${key}: expected a number`);
		}
		return field;
	};
	return {
		id: text("id"),
		title: text("title"),
		timestamp: text("timestamp"),
		cwd: text("cwd"),
		entryCount: count("entryCount"),
		malformedLines: count("malformedLines"),
		degraded: record.degraded === true,
	};
}

/** A transcript read from a session file, before any runtime exists. */
export interface SessionHistoryDto {
	events: RuntimeEvent[];
	usage: UsageReport | null;
	malformedLines: number;
}

/**
 * Read a session's transcript straight off disk.
 *
 * This is what makes switching sessions instant: the file already holds the
 * messages, so the view paints before a runtime has started. Every event is
 * parsed at the boundary like any other runtime input.
 */
export async function readSessionHistory(sessionId: string): Promise<SessionHistoryDto> {
	const raw = await invoke<unknown>("read_session_history", { sessionId });
	if (typeof raw !== "object" || raw === null) {
		throw new Error("session history: expected an object");
	}
	const record = raw as Record<string, unknown>;
	const events = record.events;
	if (!Array.isArray(events)) throw new Error("session history.events: expected an array");
	const malformed = record.malformedLines;
	return {
		events: events.map((event, index) =>
			parseRuntimeEvent(event, `session history.events[${index}]`),
		),
		usage:
			record.usage === null || record.usage === undefined
				? null
				: parseUsageReport(record.usage, "session history.usage"),
		malformedLines: typeof malformed === "number" ? malformed : 0,
	};
}
