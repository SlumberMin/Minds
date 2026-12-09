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
	| { kind: "new-session" }
	| { kind: "run-command"; commandId: string }
	| { kind: "dismiss" }
	/** The overlay just mounted and wants to be told the current state. */
	| { kind: "sync" };

/** The event the overlay sends and the shell listens for. */
export const OVERLAY_ACTION = "glass-action";

/** A command the overlay may run, as the shell sees it. */
export interface OverlayCommand {
	id: string;
	title: string;
	group: string;
	keywords: string[];
	shortcut: string | null;
	/** Why it cannot run right now, or `null` when it can. */
	disabled: string | null;
}

/**
 * What the shell tells the overlay about itself.
 *
 * The registry and the conversation state both live in the shell, so the
 * overlay cannot know what phase the session is in or which commands exist.
 * Publishing it keeps one owner for both.
 */
export interface OverlayState {
	/** The open session's phase, or `null` when no session is open. */
	phase: string | null;
	/** The open session's title, or `null`. */
	title: string | null;
	commands: OverlayCommand[];
}

/** The event the shell sends and the overlay listens for. */
export const OVERLAY_STATE = "glass-state";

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
	return listen<unknown>(OVERLAY_ACTION, (event) => {
		const action = parseAction(event.payload);
		if (action) handler(action);
	});
}

/**
 * Read an intent off the wire.
 *
 * The overlay is another window, so its payload is untrusted input like any
 * other boundary: an unknown shape is dropped rather than handed to a store.
 */
function parseAction(payload: unknown): OverlayAction | null {
	if (!payload || typeof payload !== "object") return null;
	const action = payload as Record<string, unknown>;
	if (action.kind === "new-session") return { kind: "new-session" };
	if (action.kind === "dismiss") return { kind: "dismiss" };
	if (action.kind === "sync") return { kind: "sync" };
	if (action.kind === "run-command" && typeof action.commandId === "string") {
		return { kind: "run-command", commandId: action.commandId };
	}
	if (
		action.kind === "open-session" &&
		typeof action.sessionId === "string" &&
		typeof action.cwd === "string" &&
		typeof action.title === "string"
	) {
		return {
			kind: "open-session",
			sessionId: action.sessionId,
			cwd: action.cwd,
			title: action.title,
		};
	}
	return null;
}

/** Tell the overlay what the shell is doing. */
export async function publishOverlayState(state: OverlayState): Promise<void> {
	if (!isTauriHost) return;
	const { emit } = await import("@tauri-apps/api/event");
	await emit(OVERLAY_STATE, state);
}

/** Listen for the shell's state. */
export async function onOverlayState(
	handler: (state: OverlayState) => void,
): Promise<UnlistenFn | null> {
	if (!isTauriHost) return null;
	const { listen } = await import("@tauri-apps/api/event");
	return listen<unknown>(OVERLAY_STATE, (event) => {
		const state = parseState(event.payload);
		if (state) handler(state);
	});
}

/** Read a published state off the wire; anything malformed is dropped. */
function parseState(payload: unknown): OverlayState | null {
	if (!payload || typeof payload !== "object") return null;
	const state = payload as Record<string, unknown>;
	if (!Array.isArray(state.commands)) return null;
	const commands: OverlayCommand[] = [];
	for (const entry of state.commands) {
		if (!entry || typeof entry !== "object") continue;
		const command = entry as Record<string, unknown>;
		if (typeof command.id !== "string" || typeof command.title !== "string") continue;
		commands.push({
			id: command.id,
			title: command.title,
			group: typeof command.group === "string" ? command.group : "",
			keywords: Array.isArray(command.keywords)
				? command.keywords.filter((word): word is string => typeof word === "string")
				: [],
			shortcut: typeof command.shortcut === "string" ? command.shortcut : null,
			disabled: typeof command.disabled === "string" ? command.disabled : null,
		});
	}
	return {
		phase: typeof state.phase === "string" ? state.phase : null,
		title: typeof state.title === "string" ? state.title : null,
		commands,
	};
}

/** The three caption actions for the self-drawn title area (issue #9). */
export type WindowControl = "minimize" | "toggle-maximize" | "close";

export async function windowControl(action: WindowControl): Promise<void> {
	if (!isTauriHost) return;
	const window = getCurrentWindow();
	if (action === "minimize") await window.minimize();
	else if (action === "toggle-maximize") await window.toggleMaximize();
	else await window.close();
}
