/**
 * The save model: whether the editor differs from the file, and what to show.
 *
 * Split out of the viewer so the rule can be tested without Monaco: a save that
 * silently fails to clear the dirty dot, or one that clears it before the disk
 * accepted the write, is the exact bug this guards against.
 */

export interface SaveState {
	/** Contents in the editor. */
	draft: string;
	/** Contents as last read from or written to disk. */
	saved: string;
	phase: "idle" | "saving" | "saved" | "failed";
	/** Message from a failed save, or null. */
	error: string | null;
}

export const initialSaveState: SaveState = {
	draft: "",
	saved: "",
	phase: "idle",
	error: null,
};

/** True when the editor holds unsaved changes. */
export function isDirty(state: SaveState): boolean {
	return state.draft !== state.saved;
}

/** The button is only actionable with changes and no save in flight. */
export function canSave(state: SaveState): boolean {
	return isDirty(state) && state.phase !== "saving";
}

/** Status text for the header; `null` means nothing to say. */
export function saveLabel(state: SaveState): string | null {
	if (state.phase === "saving") return "正在保存…";
	// "已保存" only means something right after a save; showing it on open would
	// claim a write that never happened.
	if (state.phase === "saved" && !isDirty(state)) return "已保存";
	return null;
}

/** A save that the shell accepted. */
export function saved(state: SaveState, written = state.draft): SaveState {
	return { ...state, saved: written, phase: "saved", error: null };
}

/** A save the shell rejected: the draft stays, the baseline does not move. */
export function failed(state: SaveState, error: string): SaveState {
	return { ...state, phase: "failed", error };
}
