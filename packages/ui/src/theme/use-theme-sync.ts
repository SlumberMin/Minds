import { useEffect } from "react";
import { applyDocumentTheme, resolveMode, systemPrefersDark } from "./resolve";
import { useThemeStore } from "./store";

/** Keep the document theme in sync with the persisted preference. */
export function useThemeSync(): void {
	const mode = useThemeStore((state) => state.mode);

	useEffect(() => {
		const apply = () => {
			applyDocumentTheme(resolveMode(mode, systemPrefersDark()));
		};
		apply();
		if (mode !== "system") {
			return;
		}
		const media = window.matchMedia("(prefers-color-scheme: dark)");
		media.addEventListener("change", apply);
		return () => {
			media.removeEventListener("change", apply);
		};
	}, [mode]);
}
