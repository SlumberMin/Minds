import {
	parseRuntimeEvent,
	parseUsageReport,
	type RuntimeEvent,
	type UsageReport,
} from "@minds/runtime-contract";
import { invoke } from "@tauri-apps/api/core";

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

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

/** Mirror of `BranchNode` in crates/runtime-omp/src/branch_tree.rs. */
export interface BranchNode {
	id: string;
	role: string;
	parentId: string | null;
	preview: string;
	timestamp: string | null;
	/**
	 * True when this entry is the leaf or an ancestor of it.
	 *
	 * The other side of a rewind stays visible but is not on the path the runtime
	 * would continue from, and conflating the two would suggest both are live.
	 */
	onActivePath: boolean;
	isLeaf: boolean;
	depth: number;
}

export interface BranchTree {
	nodes: BranchNode[];
	leafId: string | null;
	orphans: number;
	/** Lines that failed to parse in the session file. */
	malformedLines: number;
}

/**
 * The conversation as a tree.
 *
 * Read from the session file, so it costs a file read rather than a runtime
 * round trip.
 */
export async function sessionTree(sessionId: string): Promise<BranchTree> {
	const raw = await invoke<unknown>("session_tree", { sessionId });
	if (typeof raw !== "object" || raw === null) {
		throw new Error("session tree: expected an object");
	}
	const record = raw as Record<string, unknown>;
	const nodes = record.nodes;
	if (!Array.isArray(nodes)) throw new Error("session tree.nodes: expected an array");
	return {
		nodes: nodes.map((node, index) => parseBranchNode(node, `session tree.nodes[${index}]`)),
		leafId: typeof record.leafId === "string" ? record.leafId : null,
		orphans: typeof record.orphans === "number" ? record.orphans : 0,
		malformedLines: typeof record.malformedLines === "number" ? record.malformedLines : 0,
	};
}

function parseBranchNode(value: unknown, path: string): BranchNode {
	if (typeof value !== "object" || value === null) {
		throw new Error(`${path}: expected an object`);
	}
	const record = value as Record<string, unknown>;
	const text = (key: string): string => {
		const field = record[key];
		if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
		return field;
	};
	const depth = record.depth;
	if (typeof depth !== "number" || !Number.isFinite(depth)) {
		throw new Error(`${path}.depth: expected a number`);
	}
	return {
		id: text("id"),
		role: text("role"),
		parentId: typeof record.parentId === "string" ? record.parentId : null,
		preview: text("preview"),
		timestamp: typeof record.timestamp === "string" ? record.timestamp : null,
		onActivePath: record.onActivePath === true,
		isLeaf: record.isLeaf === true,
		depth,
	};
}

/**
 * Move the conversation's leaf to an earlier entry.
 *
 * The abandoned side stays in the file, so this is a rewind rather than a
 * delete — which is what makes it safe to offer without a confirmation dialog
 * per step.
 */
export async function navigateTree(
	sessionId: string,
	entryId: string,
	summarize: boolean,
): Promise<void> {
	try {
		await invoke("navigate_tree", { sessionId, entryId, summarize });
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Copy the conversation through `entryId` into a new session file.
 *
 * The runtime reports whether it forked but not which id it chose, so callers
 * re-read the session list afterwards.
 */
export async function forkSession(sessionId: string, entryId: string | null): Promise<void> {
	try {
		await invoke("fork_session", { sessionId, entryId });
	} catch (error) {
		throw toError(error);
	}
}

/** Rename a session; the runtime stores the name in its own file. */
export async function renameSession(sessionId: string, name: string): Promise<void> {
	try {
		await invoke("rename_session", { sessionId, name });
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Delete a session from disk.
 *
 * Closes it first if it is open, then removes the session directory. The
 * runtime owns the files; this is a convenience for cleaning up old
 * conversations.
 */
export async function deleteSession(sessionId: string): Promise<void> {
	try {
		await invoke("delete_session", { sessionId });
	} catch (error) {
		throw toError(error);
	}
}

/** Mirror of `SearchHit` in crates/runtime-omp/src/search.rs. */
export interface SearchHit {
	sessionId: string;
	entryId: string;
	role: string;
	excerpt: string;
	/** Character offset of the match inside `excerpt`. */
	matchAt: number;
	timestamp: string | null;
}

/**
 * Search every session transcript.
 *
 * A scan, not an index: the whole directory is small enough that a scan is
 * imperceptible, and an index would go stale every time the runtime appends.
 */
export async function searchSessions(needle: string): Promise<SearchHit[]> {
	try {
		const raw = await invoke<unknown>("search_sessions", { needle });
		if (!Array.isArray(raw)) throw new Error("search: expected an array");
		return raw.map((entry, index) => {
			const record = entry as Record<string, unknown>;
			const text = (key: string): string => {
				const field = record[key];
				if (typeof field !== "string") throw new Error(`search[${index}].${key}`);
				return field;
			};
			const at = record.matchAt;
			return {
				sessionId: text("sessionId"),
				entryId: text("entryId"),
				role: text("role"),
				excerpt: text("excerpt"),
				matchAt: typeof at === "number" ? at : 0,
				timestamp: typeof record.timestamp === "string" ? record.timestamp : null,
			};
		});
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Sessions the desktop shell still holds open.
 *
 * A webview reload drops the renderer's state but not the shell's sessions:
 * the runtime process, its pump and the event broadcast keep running. The
 * renderer reads this at startup to take a surviving session back without
 * opening it again — opening it again would be refused as "already open".
 */
export async function listOpenSessions(): Promise<string[]> {
	const raw = await invoke<unknown>("list_open_sessions");
	if (!Array.isArray(raw)) throw new Error("open sessions: expected an array");
	return raw.filter((entry): entry is string => typeof entry === "string");
}
