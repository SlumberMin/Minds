/**
 * A file the user asked to see, from anywhere in the app.
 *
 * Tool calls name paths in the runtime's terms; the workspace view shows files
 * in its own terms. This store is the hand-off between the two: a transcript row
 * says "open this", the shell resolves it against the open workspaces, and the
 * workspace view consumes the result. Neither side imports the other.
 */
import { create } from "zustand";
import { isTauriHost, locatePath } from "../../../bridge";

/** Which tab of the workspace's artefact pane the file should open in. */
export type OpenKind = "file" | "diff" | "checks";

export interface OpenTarget {
	workspaceId: string;
	/** Workspace-relative path, as the shell resolved it. */
	path: string;
	kind: OpenKind;
	/** Bumped per request so the view re-opens the same file on a second click. */
	nonce: number;
}

interface OpenTargetState {
	target: OpenTarget | null;
	/** Why a path could not be opened, when the shell said so. */
	error: string | null;
	open: (path: string, kind?: OpenKind) => Promise<void>;
	clear: () => void;
}

let nonce = 0;

export const useOpenTargetStore = create<OpenTargetState>()((set) => ({
	target: null,
	error: null,

	open: async (path, kind = "file") => {
		if (!isTauriHost) {
			set({ error: "浏览器预览不会打开本机文件。" });
			return;
		}
		try {
			const located = await locatePath(path);
			if (!located) {
				set({ error: "这个路径不在已打开的工作区里。", target: null });
				return;
			}
			nonce += 1;
			set({
				target: { workspaceId: located.workspaceId, path: located.path, kind, nonce },
				error: null,
			});
		} catch (failure) {
			set({ error: failure instanceof Error ? failure.message : String(failure), target: null });
		}
	},

	clear: () => set({ target: null, error: null }),
}));
