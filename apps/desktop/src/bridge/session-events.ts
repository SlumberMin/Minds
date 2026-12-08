import type { UnlistenFn } from "@tauri-apps/api/event";
import { isTauriHost } from "./index";

/** The event the shell emits when the session directory changed. */
export const SESSIONS_CHANGED = "sessions-changed";

/**
 * Watch for session-directory changes.
 *
 * The runtime owns those files: it writes a session as the conversation
 * grows, and another harness may write one too. Without this the list only
 * changes when the user asks for it.
 *
 * The callback carries no payload on purpose. What changed is not the
 * watcher's business — the list re-reads the index and decides.
 */
export async function onSessionsChanged(handler: () => void): Promise<UnlistenFn | null> {
	if (!isTauriHost) return null;
	const { listen } = await import("@tauri-apps/api/event");
	return listen(SESSIONS_CHANGED, () => {
		handler();
	});
}
