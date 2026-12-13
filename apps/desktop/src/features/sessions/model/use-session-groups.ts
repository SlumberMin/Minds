import { useEffect, useMemo, useState } from "react";
import {
	isTauriHost,
	locatePath,
	type SessionSummaryDto,
	type WorkspaceDto,
} from "../../../bridge";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";
import { groupSessions, sessionPathKey } from "./session-groups";

/** Cache by directory for the lifetime of this registry, including in-flight lookups. */
function directoryLookup(workspaces: readonly WorkspaceDto[]) {
	const byId = new Map(workspaces.map((entry) => [entry.id, entry]));
	const cache = new Map<string, Promise<WorkspaceDto | undefined>>();
	return (key: string, cwd: string) => {
		const cached = cache.get(key);
		if (cached) return cached;
		const result = locatePath(cwd)
			.then((location) => (location ? byId.get(location.workspaceId) : undefined))
			.catch(() => {
				// Keep the folder group visible. Retry on the next index refresh.
				cache.delete(key);
				return undefined;
			});
		cache.set(key, result);
		return result;
	};
}

/** The host alone knows which open workspace contains a subdirectory. */
export function useSessionGroups(sessions: readonly SessionSummaryDto[]) {
	const workspaces = useWorkspaceStore((state) => state.workspaces);
	const lookup = useMemo(() => directoryLookup(workspaces), [workspaces]);
	const [resolved, setResolved] = useState<{
		lookup: typeof lookup;
		folders: Map<string, WorkspaceDto>;
	}>();

	useEffect(() => {
		if (!isTauriHost || !workspaces.length || !sessions.length) return;
		const paths = new Map<string, string>();
		for (const { cwd } of sessions) {
			const key = sessionPathKey(cwd);
			if (/^(?:\/|[a-z]:\/)/.test(key) && !paths.has(key)) paths.set(key, cwd);
		}
		let cancelled = false;
		// The shell serialises directory resolution. Avoid flooding it on large histories.
		void (async () => {
			const folders = new Map<string, WorkspaceDto>();
			for (const [key, cwd] of paths) {
				const workspace = await lookup(key, cwd);
				if (cancelled) return;
				if (workspace) folders.set(key, workspace);
			}
			setResolved({ lookup, folders });
		})();
		return () => {
			cancelled = true;
		};
	}, [sessions, lookup, workspaces]);

	const folders = resolved?.lookup === lookup ? resolved.folders : undefined;
	return useMemo(() => groupSessions(sessions, folders), [sessions, folders]);
}
