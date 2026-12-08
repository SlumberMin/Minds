/**
 * A group the app asked the settings view to show.
 *
 * The palette can open settings at a specific group, but settings is a view the
 * user may already be looking at — writing the remembered group and hoping for
 * a remount would do nothing. This is the one-shot request the view consumes.
 */
import { create } from "zustand";
import type { SettingsGroupId } from "./settings-nav";

interface SettingsFocusState {
	/** The group asked for, or `null` when there is nothing pending. */
	requested: SettingsGroupId | null;
	open: (group: SettingsGroupId) => void;
	clear: () => void;
}

export const useSettingsFocusStore = create<SettingsFocusState>()((set) => ({
	requested: null,
	open: (group) => set({ requested: group }),
	clear: () => set({ requested: null }),
}));
