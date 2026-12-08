import type { SessionRef } from "@minds/runtime-contract";
import { useEffect } from "react";
import { isTauriHost, logFromRenderer, onOverlayAction, openGlassOverlay } from "../../../bridge";
import { commands } from "../../palette/model/command-registry";

/**
 * Wire the shell to the glass overlay.
 *
 * The overlay is a second window with its own renderer, so it cannot reach
 * the shell's stores: it sends an intent and this side decides what it
 * means. The intent carries the session's own working directory, because the
 * runtime needs it to find the session and the index is not in the overlay.
 *
 * Opening happens here rather than during startup: a second WebView2 created
 * while the first one is still coming up fails with `ERROR_INVALID_STATE`.
 * The native tier is opt-in on the Rust side, so the call is harmless when it
 * is off — it answers false and the CSS glass stays the interaction layer.
 */
export function useGlassOverlay(options: {
	/** The runtime the shell would open a session with; null before it is known. */
	runtimeId: string | null;
	/** Take over a session the overlay asked for. */
	switchTo: (session: SessionRef, runtimeId: string) => void;
}): void {
	const { runtimeId, switchTo } = options;

	useEffect(() => {
		if (!isTauriHost) return;
		void openGlassOverlay().catch((error: unknown) => {
			// The overlay is an extra, not a requirement: a failure here must
			// not disturb the shell. It is still worth a line in the log —
			// otherwise "the glass did not appear" has no explanation at all.
			void logFromRenderer("error", "glass", `overlay not opened: ${String(error)}`);
		});
	}, []);

	useEffect(() => {
		let unlisten: (() => void) | null = null;
		let disposed = false;
		void onOverlayAction((action) => {
			if (action.kind === "new-session") {
				void commands.run("session.new");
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
