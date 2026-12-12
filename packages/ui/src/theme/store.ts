import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { ThemeMode } from "./resolve";

interface ThemeState {
	mode: ThemeMode;
	setMode: (mode: ThemeMode) => void;
}

/**
 * Persisted under the `minds.theme` localStorage key. The FOUC-prevention
 * bootstrap script in `apps/desktop/index.html` reads the same key — keep the
 * two in sync.
 */
export const useThemeStore = create<ThemeState>()(
	persist(
		(set) => ({
			mode: "system",
			setMode: (mode) => {
				set({ mode });
			},
		}),
		{
			name: "minds.theme",
			version: 1,
			// localStorage is user-writable: an unknown persisted mode must not
			// reach resolveMode (it would write an illegal color-scheme).
			merge: (persisted, current) => {
				const mode = (persisted as { mode?: unknown } | undefined)?.mode;
				const valid = mode === "light" || mode === "dark" || mode === "system";
				return { ...current, mode: valid ? mode : "system" };
			},
		},
	),
);
