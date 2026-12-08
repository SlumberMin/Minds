import { useEffect, useState } from "react";
import { isTauriHost, locatePath, type WorkspaceDto } from "../../../bridge";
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
	const [locatedId, setLocatedId] = useState<string | null>(null);
	const [resolving, setResolving] = useState(false);

	useEffect(() => {
		if (!cwd || !isTauriHost) {
			setLocatedId(null);
			return;
		}
		let cancelled = false;
		setResolving(true);
		void locatePath(cwd)
			.then((located) => {
				if (!cancelled) setLocatedId(located?.workspaceId ?? null);
			})
			.catch(() => {
				if (!cancelled) setLocatedId(null);
			})
			.finally(() => {
				if (!cancelled) setResolving(false);
			});
		return () => {
			cancelled = true;
		};
	}, [cwd]);

	const workspace = locatedId ? (workspaces.find((entry) => entry.id === locatedId) ?? null) : null;
	return { workspace, resolving };
}
