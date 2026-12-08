import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriHost } from "./host";

/** The label of the window the renderer belongs to. */
export function currentWindowLabel(): string | null {
	if (!isTauriHost) return null;
	try {
		return getCurrentWindow().label;
	} catch {
		return null;
	}
}

/**
 * What the glass overlay asked the shell to do.
 *
 * The overlay is a separate renderer with its own JavaScript context, so it
 * cannot reach the shell's stores — it sends an intent and the shell decides.
 * The intent carries what the shell needs (the session's own working
 * directory, for instance) so the shell never has to look it up again.
 */
export type OverlayAction =
	| { kind: "open-session"; sessionId: string; cwd: string; title: string }
	| { kind: "new-session" };

/** The event the overlay sends and the shell listens for. */
export const OVERLAY_ACTION = "glass-action";

/** Send an intent to the shell. */
export async function sendOverlayAction(action: OverlayAction): Promise<void> {
	if (!isTauriHost) return;
	const { emit } = await import("@tauri-apps/api/event");
	await emit(OVERLAY_ACTION, action);
}

/** Listen for the overlay's intents. */
export async function onOverlayAction(
	handler: (action: OverlayAction) => void,
): Promise<UnlistenFn | null> {
	if (!isTauriHost) return null;
	const { listen } = await import("@tauri-apps/api/event");
	return listen<OverlayAction>(OVERLAY_ACTION, (event) => {
		const action = event.payload;
		if (!action || typeof action !== "object") return;
		if (action.kind === "new-session") {
			handler({ kind: "new-session" });
			return;
		}
		if (
			action.kind === "open-session" &&
			typeof action.sessionId === "string" &&
			typeof action.cwd === "string" &&
			typeof action.title === "string"
		) {
			handler({
				kind: "open-session",
				sessionId: action.sessionId,
				cwd: action.cwd,
				title: action.title,
			});
		}
	});
}

/** Hide the window this renderer belongs to. */
export async function hideCurrentWindow(): Promise<void> {
	if (!isTauriHost) return;
	try {
		await getCurrentWindow().hide();
	} catch {
		// The window may already be gone; nothing to hide then.
	}
}
