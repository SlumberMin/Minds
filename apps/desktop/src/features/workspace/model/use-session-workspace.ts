import { useEffect, useState } from "react";
import { isTauriHost, locatePath, type WorkspaceDto } from "../../../bridge";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { taskWorkspaceFor, useTaskWorkspaceStore } from "./task-workspace-store";
import { useWorkspaceStore } from "./workspace-store";

export interface SessionWorkspace {
	/** The open folder that contains the conversation's directory, when one does. */
	workspace: WorkspaceDto | null;
	/** True while the shell is still answering. */
	resolving: boolean;
}

/**
 * Which open workspace the conversation's directory belongs to.
 *
 * The session's `cwd` is an absolute path and the renderer is never given
 * workspace roots, so the question goes to the shell: `locate_path` answers
 * "which workspace is this in" and nothing else. `null` is a normal answer —
 * the conversation simply runs outside every open folder.
 */
export function useSessionWorkspace(cwd: string | null): SessionWorkspace {
	const workspaces = useWorkspaceStore((state) => state.workspaces);
	const [located, setLocated] = useState<{ cwd: string; id: string | null } | null>(null);
	const [resolving, setResolving] = useState(false);

	useEffect(() => {
		if (!cwd || !isTauriHost) {
			setLocated(null);
			setResolving(false);
			return;
		}
		let cancelled = false;
		setResolving(true);
		void locatePath(cwd)
			.then((match) => {
				if (!cancelled) setLocated({ cwd, id: match?.workspaceId ?? null });
			})
			.catch(() => {
				if (!cancelled) setLocated({ cwd, id: null });
			})
			.finally(() => {
				if (!cancelled) setResolving(false);
			});
		return () => {
			cancelled = true;
		};
	}, [cwd]);

	// Before the host reports a directory, a task started inside a project is
	// still in that project: the host resolves the same id to the same root.
	const sessionId = useConversationStore((state) => state.sessionId);
	const started = useTaskWorkspaceStore((state) => taskWorkspaceFor(state, sessionId));
	const bound = useConversationStore((state) => state.workspaceId);
	const id = bound ?? (cwd ? (located?.cwd === cwd ? located.id : null) : started);
	const workspace = id ? (workspaces.find((entry) => entry.id === id) ?? null) : null;
	return { workspace, resolving };
}
