/**
 * Workspace registry state: which folders are open and which one is current.
 *
 * The registry itself lives in the shell (it holds the absolute roots); this
 * store only holds the ids and names the renderer is allowed to see. The header
 * selector and the workspace view read the same list, so "the folder I am
 * looking at" means one thing everywhere.
 */
import { create } from "zustand";
import {
	addWorkspace,
	isTauriHost,
	listWorkspaces,
	pickWorkspaceFolder,
	type WorkspaceDto,
} from "../../../bridge";

interface WorkspaceState {
	workspaces: WorkspaceDto[];
	/** The folder the workspace view shows; `null` until one is chosen. */
	activeId: string | null;
	/** True once the user picked a folder themselves; a default no longer applies. */
	chosen: boolean;
	/** The folder to show when the conversation runs outside every open folder. */
	defaultId: string | null;
	error: string | null;
	load: () => Promise<void>;
	/** Register a directory the user picks. `null` means the dialog was dismissed. */
	addPicked: () => Promise<WorkspaceDto | null>;
	setActive: (id: string) => void;
	/** Remember (or clear) the default folder; `null` means "no preference". */
	setDefault: (id: string | null) => void;
	/**
	 * Show a default folder, unless the user already chose one.
	 *
	 * The session's own directory comes first, then the remembered default. Both
	 * are defaults, not preferences: overriding a folder the user opened by hand
	 * would make the workspace view feel like it has a mind of its own.
	 */
	applyDefault: (id: string | null) => void;
}

const DEFAULT_KEY = "minds.workspace.default";

/** Never trust a persisted id: a folder that is no longer open must not stick. */
function readDefaultId(storage: Pick<Storage, "getItem"> = localStorage): string | null {
	try {
		const stored = storage.getItem(DEFAULT_KEY);
		return stored && stored.length > 0 ? stored : null;
	} catch {
		return null;
	}
}

function writeDefaultId(
	id: string | null,
	storage: Pick<Storage, "setItem" | "removeItem"> = localStorage,
): void {
	try {
		if (id === null) storage.removeItem(DEFAULT_KEY);
		else storage.setItem(DEFAULT_KEY, id);
	} catch {
		// A blocked storage only costs the preference across restarts.
	}
}

export const useWorkspaceStore = create<WorkspaceState>()((set, get) => ({
	workspaces: [],
	activeId: null,
	chosen: false,
	defaultId: readDefaultId(),
	error: null,

	load: async () => {
		try {
			// The browser preview has no shell to ask; an empty list is correct
			// there rather than an error about a missing IPC bridge.
			const listed = isTauriHost ? await listWorkspaces() : [];
			set((state) => ({
				workspaces: listed,
				activeId: listed.some((entry) => entry.id === state.activeId)
					? state.activeId
					: (listed[0]?.id ?? null),
				// A remembered folder that is no longer open is not a preference any
				// more, so it is dropped rather than shown as an empty pane.
				defaultId: listed.some((entry) => entry.id === state.defaultId) ? state.defaultId : null,
				error: null,
			}));
		} catch (error) {
			set({ error: error instanceof Error ? error.message : String(error) });
		}
	},

	addPicked: async () => {
		try {
			const path = await pickWorkspaceFolder();
			if (!path) return null;
			const added = await addWorkspace(path);
			// `addWorkspace` is idempotent for the same directory, so a second pick
			// must not duplicate the row.
			set((state) => ({
				workspaces: state.workspaces.some((entry) => entry.id === added.id)
					? state.workspaces
					: [...state.workspaces, added],
				activeId: added.id,
				chosen: true,
				error: null,
			}));
			return added;
		} catch (error) {
			set({ error: error instanceof Error ? error.message : String(error) });
			return null;
		}
	},

	setActive: (id) => {
		if (get().workspaces.some((entry) => entry.id === id)) set({ activeId: id, chosen: true });
	},

	setDefault: (id) => {
		writeDefaultId(id);
		set({ defaultId: id });
	},

	applyDefault: (id) => {
		const state = get();
		if (state.chosen) return;
		const preferred = id ?? state.defaultId;
		if (preferred && state.workspaces.some((entry) => entry.id === preferred)) {
			set({ activeId: preferred });
		}
	},
}));
