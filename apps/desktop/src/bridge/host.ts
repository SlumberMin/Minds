/**
 * Whether the renderer runs inside the Tauri shell.
 *
 * Its own module because both the bridge index and the feature code need it,
 * and a feature must never import `@tauri-apps/api` directly — only the
 * bridge may (AGENTS.md rule 5).
 */
export const isTauriHost: boolean =
	typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
