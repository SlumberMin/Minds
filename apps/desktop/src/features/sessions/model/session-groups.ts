import type { SearchHit, SessionSummaryDto, WorkspaceDto } from "../../../bridge";
import { cwdLabel } from "./session-list-store";

export interface SessionGroup {
	key: string;
	label: string;
	/** A recorded working directory, never a guessed workspace root. */
	path: string;
	pathHint: string;
	sessions: SessionSummaryDto[];
}

/** Only Windows drive and UNC paths fold case. Keep POSIX names case-sensitive. */
export function sessionPathKey(cwd: string): string {
	if (!cwd.trim()) return "";
	const windows = /^(?:[a-z]:[\\/]|[\\/]{2}[^\\/])/i.test(cwd);
	if (!windows) return cwd.replace(/\/+/g, "/").replace(/(.)\/$/, "$1");
	const path = cwd
		.replaceAll("\\", "/")
		.replace(/^\/\/\?\/unc\//i, "//")
		.replace(/^\/\/\?\/(?=[a-z]:\/)/i, "")
		.replace(/([^/])\/+/g, "$1/")
		.replace(/([^:])\/$/, "$1");
	return path.toLowerCase();
}

/**
 * The index is newest first. The first occurrence sets the position of each
 * group, and the original row (including its exact cwd) survives every filter.
 */
export function groupSessions(
	sessions: readonly SessionSummaryDto[],
	workspaces: ReadonlyMap<string, WorkspaceDto> = new Map(),
): SessionGroup[] {
	const groups = new Map<string, SessionGroup>();
	const labels = new Map<string, SessionGroup[]>();
	for (const session of sessions) {
		const path = sessionPathKey(session.cwd);
		const workspace = path ? workspaces.get(path) : undefined;
		const key = workspace ? `workspace:${workspace.id}` : `path:${path}`;
		const existing = groups.get(key);
		if (existing) {
			existing.sessions.push(session);
			continue;
		}
		const label = workspace?.name || (path ? cwdLabel(session.cwd) : "未关联工作区");
		const name = label.toLowerCase();
		const group = {
			key,
			label,
			path: path ? session.cwd : "",
			pathHint: "",
			sessions: [session],
		};
		groups.set(key, group);
		const peers = labels.get(name);
		if (peers) peers.push(group);
		else labels.set(name, [group]);
	}
	// Omit shared parents so the distinguishing part fits even in a narrow sidebar.
	for (const peers of labels.values()) {
		if (peers.length < 2) continue;
		const paths = peers.map((group) => ({ group, parts: group.path.split(/[\\/]/) }));
		let shared = 0;
		while (
			paths.every(
				({ parts }) => parts.length > shared + 1 && parts[shared] === paths[0]?.parts[shared],
			)
		) {
			shared++;
		}
		for (const { group, parts } of paths) {
			group.pathHint = shared > 1 ? `…/${parts.slice(shared).join("/")}` : group.path;
		}
	}
	return [...groups.values()];
}

export function filterSessionGroups(
	groups: readonly SessionGroup[],
	query: string,
	hits: ReadonlyMap<string, SearchHit[]>,
): readonly SessionGroup[] {
	const needle = query.trim().toLowerCase();
	if (!needle) return groups;
	const path = sessionPathKey(needle.replaceAll("\\", "/"));
	return groups.flatMap((group) => {
		if (group.label.toLowerCase().includes(needle)) return [group];
		const sessions = group.sessions.filter(
			(session) =>
				hits.has(session.id) ||
				session.title.toLowerCase().includes(needle) ||
				sessionPathKey(session.cwd).toLowerCase().includes(path),
		);
		return sessions.length ? [{ ...group, sessions }] : [];
	});
}
