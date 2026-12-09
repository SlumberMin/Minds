/**
 * Which registered workspace a new task was started in.
 *
 * A task started from a project entry sends only the workspace id; the host
 * resolves it to a directory and reports that directory when the session binds.
 * Until then the conversation has no `cwd`, and without this the header would
 * say "未选择工作区" for a task the user just started inside a project. Keyed by
 * session id so a later, unrelated session never inherits it.
 */
import { create } from "zustand";

interface TaskWorkspaceStore {
	sessionId: string | null;
	workspaceId: string | null;
	bind: (sessionId: string, workspaceId: string | null) => void;
}

export const useTaskWorkspaceStore = create<TaskWorkspaceStore>()((set) => ({
	sessionId: null,
	workspaceId: null,
	bind: (sessionId, workspaceId) => set({ sessionId, workspaceId }),
}));

/** The workspace a session was started in, if this window started it in one. */
export function taskWorkspaceFor(
	state: Pick<TaskWorkspaceStore, "sessionId" | "workspaceId">,
	sessionId: string | null,
): string | null {
	if (sessionId === null || state.sessionId !== sessionId) return null;
	return state.workspaceId;
}
