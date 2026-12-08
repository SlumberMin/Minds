import { isTauriHost } from "./host";

/**
 * The user's home directory, or null when there is no shell to ask.
 *
 * `~`-relative rules cannot be resolved without it, and the renderer has no
 * other way to learn it: the runtime only ever reports the working directory
 * of a session, which is not the home directory.
 */
export async function homeDirectory(): Promise<string | null> {
	if (!isTauriHost) return null;
	try {
		const { homeDir } = await import("@tauri-apps/api/path");
		const path = await homeDir();
		return path.length > 0 ? path : null;
	} catch {
		// A shell that cannot answer leaves the rules unresolved rather than
		// guessing a home directory that would silently mis-match paths.
		return null;
	}
}
