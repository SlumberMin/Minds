/**
 * Shell layout state.
 *
 * Only what the window frame owns: how wide the session sidebar is, whether it
 * is collapsed, and what the right-hand context panel is showing. Conversation
 * state lives in the conversation store, and runtime state lives in the
 * runtime — this store never holds either.
 *
 * The panel has four modes (design doc §6.1):
 * - `auto`     — shows the pending queue when the agent is blocked on the user;
 * - `execution`— shows tool calls and subagents;
 * - `usage`    — shows tokens, cost and context occupancy;
 * - `hidden`   — closed, whatever the queue holds.
 *
 * `auto` is the default because a blocked agent is the one thing the user must
 * not be able to miss; the other two are opened deliberately. `hidden` exists
 * because closing the panel has to work even while something is pending — the
 * header's pending badge is what stays visible then.
 */
import { create } from "zustand";

export type ContextPanelMode = "hidden" | "auto" | "execution" | "usage";

export const SIDEBAR_MIN = 240;
export const SIDEBAR_MAX = 320;
export const SIDEBAR_DEFAULT = 280;

const WIDTH_KEY = "minds.shell.sidebarWidth";

export function clampSidebarWidth(width: number): number {
	if (!Number.isFinite(width)) return SIDEBAR_DEFAULT;
	return Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Math.round(width)));
}

function readStoredWidth(): number {
	try {
		const raw = window.localStorage.getItem(WIDTH_KEY);
		if (!raw) return SIDEBAR_DEFAULT;
		return clampSidebarWidth(Number.parseInt(raw, 10));
	} catch {
		return SIDEBAR_DEFAULT;
	}
}

function writeStoredWidth(width: number): void {
	try {
		window.localStorage.setItem(WIDTH_KEY, String(width));
	} catch {
		// A window without storage still works; the width just is not kept.
	}
}

export interface ShellState {
	sidebarWidth: number;
	sidebarCollapsed: boolean;
	panelMode: ContextPanelMode;
	/** The pending request shown in the modal, if any. */
	modalRequestId: string | null;
	setSidebarWidth: (width: number) => void;
	toggleSidebar: () => void;
	setSidebarCollapsed: (collapsed: boolean) => void;
	setPanelMode: (mode: ContextPanelMode) => void;
	setModalRequestId: (id: string | null) => void;
}

export const useShellStore = create<ShellState>()((set, get) => ({
	sidebarWidth: typeof window === "undefined" ? SIDEBAR_DEFAULT : readStoredWidth(),
	sidebarCollapsed: false,
	panelMode: "auto",
	modalRequestId: null,

	setSidebarWidth: (width) => {
		const next = clampSidebarWidth(width);
		writeStoredWidth(next);
		set({ sidebarWidth: next });
	},

	toggleSidebar: () => set({ sidebarCollapsed: !get().sidebarCollapsed }),
	setSidebarCollapsed: (collapsed) => set({ sidebarCollapsed: collapsed }),

	setPanelMode: (mode) => set({ panelMode: mode }),
	setModalRequestId: (id) => set({ modalRequestId: id }),
}));
