export type ThemeMode = "light" | "dark" | "system";
export type ResolvedMode = "light" | "dark";

export function systemPrefersDark(): boolean {
	return typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches;
}

/** Collapse a theme mode plus the OS preference into a concrete mode. */
export function resolveMode(mode: ThemeMode, systemDark: boolean): ResolvedMode {
	if (mode === "system") {
		return systemDark ? "dark" : "light";
	}
	return mode;
}

/**
 * Reflect the resolved mode onto the document: the `dark` class drives the
 * token overrides and `color-scheme` drives native scrollbars and form
 * controls. The inline bootstrap script in `index.html` must stay in sync.
 */
export function applyDocumentTheme(resolved: ResolvedMode): void {
	const root = document.documentElement;
	root.classList.toggle("dark", resolved === "dark");
	root.style.colorScheme = resolved;
}
