/**
 * One repository's status, shared by the two places that show it.
 *
 * The Git tab needs the whole repository state to stage and commit; the file
 * tree only needs to mark which rows changed. Asking git twice for the same
 * answer would let the two views disagree, so one store holds it and both read
 * from there.
 */
import { create } from "zustand";
import { type GitFileChange, gitStatus, isTauriHost, type RepositoryState } from "../../../bridge";

interface GitStatusState {
	workspaceId: string | null;
	repository: RepositoryState | null;
	loading: boolean;
	error: string | null;
	/** Read (or join an in-flight read for) this workspace's status. */
	load: (workspaceId: string) => Promise<RepositoryState | null>;
}

let inflight: { workspaceId: string; promise: Promise<RepositoryState | null> } | null = null;

export const useGitStatusStore = create<GitStatusState>()((set, get) => ({
	workspaceId: null,
	repository: null,
	loading: false,
	error: null,

	load: async (workspaceId) => {
		if (!isTauriHost) return null;
		if (inflight && inflight.workspaceId === workspaceId) return inflight.promise;
		// Switching folders must not leave the previous repository's changes on
		// screen while the new read is in flight.
		const switching = get().workspaceId !== workspaceId;
		set(
			switching
				? { workspaceId, loading: true, repository: null, error: null }
				: { workspaceId, loading: true },
		);

		const promise = (async () => {
			try {
				const repository = await gitStatus(workspaceId);
				if (get().workspaceId === workspaceId) set({ repository, loading: false, error: null });
				return repository;
			} catch (error) {
				if (get().workspaceId === workspaceId) {
					set({ loading: false, error: error instanceof Error ? error.message : String(error) });
				}
				// The panel branches on a rejection to show its own failure state.
				throw error;
			}
		})();

		inflight = { workspaceId, promise };
		void promise
			.catch(() => undefined)
			.finally(() => {
				if (inflight?.promise === promise) inflight = null;
			});
		return promise;
	},
}));

/** The changed paths of the loaded repository, for marking file-tree rows. */
export function changesOf(state: GitStatusState): GitFileChange[] {
	return state.repository?.changes ?? [];
}
