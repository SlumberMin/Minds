import type { SessionRef } from "@minds/runtime-contract";
import { useEffect, useSyncExternalStore } from "react";
import {
	dismissGlassOverlay,
	isTauriHost,
	type OverlayCommand,
	onOverlayAction,
	publishOverlayState,
} from "../../../bridge";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { commands, commandVersion, subscribeCommands } from "../../palette/model/command-registry";

/**
 * The commands the overlay is allowed to run.
 *
 * Live entries (sessions, models) are left out: they are unbounded, and a
 * floating panel that lists every conversation is a second session list. The
 * overlay has its own recent-conversations list for those.
 */
function overlayCommands(): OverlayCommand[] {
	return commands
		.all()
		.filter((command) => command.searchOnly !== true)
		.map((command) => ({
			id: command.id,
			title: command.title,
			group: command.group,
			keywords: [...(command.keywords ?? [])],
			shortcut: command.shortcut ?? null,
			disabled: command.disabledReason?.() ?? null,
		}));
}

/** Tell the overlay what the shell is, right now. */
function publish(phase: string | null, title: string | null): void {
	void publishOverlayState({ phase, title, commands: overlayCommands() });
}

/** The same thing, read from the store for a caller that is not rendering. */
function publishCurrent(): void {
	const state = useConversationStore.getState();
	publish(state.sessionId ? state.phase : null, state.sessionTitle);
}

/**
 * Wire the shell to the glass overlay.
 *
 * The overlay is a second window with its own renderer, so it cannot reach the
 * shell's stores: it sends an intent and this side decides what it means. The
 * intent carries the session's own working directory, because the runtime
 * needs it to find the session and the index is not in the overlay.
 *
 * It never opens the overlay by itself. A panel that appears on launch, over
 * whatever the user was doing, is an interruption; the hotkey and the palette
 * command are the two ways in.
 */
export function useGlassOverlay(options: {
	/** The runtime the shell would open a session with; null before it is known. */
	runtimeId: string | null;
	/** Take over a session the overlay asked for. */
	switchTo: (session: SessionRef, runtimeId: string) => void;
}): void {
	const { runtimeId, switchTo } = options;

	const phase = useConversationStore((state) => state.phase);
	const title = useConversationStore((state) => state.sessionTitle);
	const sessionId = useConversationStore((state) => state.sessionId);
	const registryVersion = useSyncExternalStore(subscribeCommands, commandVersion);

	// Every change in what the shell is doing is announced, so the panel never
	// shows a phase that has already ended.
	useEffect(() => {
		if (!isTauriHost) return;
		void registryVersion;
		publish(sessionId ? phase : null, title);
	}, [phase, title, sessionId, registryVersion]);

	useEffect(() => {
		let unlisten: (() => void) | null = null;
		let disposed = false;
		void onOverlayAction((action) => {
			if (action.kind === "sync") {
				publishCurrent();
				return;
			}
			// Every other intent means "take me there": the panel goes away and
			// the shell comes forward, whether or not the action has finished.
			void dismissGlassOverlay();
			if (action.kind === "dismiss") return;
			if (action.kind === "new-session") {
				void commands.run("session.new");
				return;
			}
			if (action.kind === "run-command") {
				void commands.run(action.commandId);
				return;
			}
			void switchTo(
				{ sessionId: action.sessionId, cwd: action.cwd, title: action.title },
				runtimeId ?? "omp",
			);
		}).then((stop) => {
			// The listener may arrive after the component is gone (the
			// subscription is asynchronous): an untracked listener would keep
			// the old closure alive and fire into a shell that moved on.
			if (disposed) {
				stop?.();
				return;
			}
			unlisten = stop;
		});
		return () => {
			disposed = true;
			unlisten?.();
		};
	}, [runtimeId, switchTo]);
}
