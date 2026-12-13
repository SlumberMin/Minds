/**
 * Session list state: read-only index rows plus the display states the list
 * view needs (loading, empty, error, data, and the "degraded" edge case).
 */
import { create } from "zustand";
import { isTauriHost } from "../../../bridge/host";
import { listSessions, type SessionSummaryDto } from "../../../bridge/session-list";

export type SessionListPhase = "idle" | "loading" | "ready" | "error";

interface SessionListState {
	phase: SessionListPhase;
	sessions: SessionSummaryDto[];
	error: string | null;
	/** In memory so visiting the branch tree or hiding the sidebar keeps the folds. */
	collapsed: ReadonlySet<string>;
	setCollapsed: (key: string, collapsed: boolean) => void;
	load: () => Promise<void>;
}

/** Formats a runtime timestamp for display, falling back to the raw string. */
export function formatSessionTime(timestamp: string): string {
	const date = new Date(timestamp);
	if (Number.isNaN(date.getTime())) return timestamp;
	return date.toLocaleString(undefined, {
		month: "2-digit",
		day: "2-digit",
		hour: "2-digit",
		minute: "2-digit",
	});
}

/** The last path segment of a working directory, for a compact label. */
export function cwdLabel(cwd: string): string {
	const parts = cwd.split(/[\\/]/).filter(Boolean);
	return parts.at(-1) ?? cwd;
}

export const useSessionListStore = create<SessionListState>()((set) => ({
	phase: "idle",
	sessions: [],
	error: null,
	collapsed: new Set(),
	setCollapsed: (key, value) => {
		set((state) => {
			if (state.collapsed.has(key) === value) return state;
			const collapsed = new Set(state.collapsed);
			if (value) collapsed.add(key);
			else collapsed.delete(key);
			return { collapsed };
		});
	},
	load: async () => {
		set({ phase: "loading", error: null });
		try {
			if (!isTauriHost) {
				// The browser preview has no session directory to read; showing an
				// empty list is honest, and the demo conversation still works.
				set({ phase: "ready", sessions: [] });
				return;
			}
			const sessions = await listSessions();
			set({ phase: "ready", sessions });
		} catch (error) {
			set({
				phase: "error",
				error: error instanceof Error ? error.message : String(error),
			});
		}
	},
}));
