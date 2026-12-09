import { type Dispatch, type SetStateAction, useEffect } from "react";
import type { View } from "../components/nav-rail";
import { gateOf, useCapabilityStore } from "../features/conversation/model/capability-store";
import { canAbort, useConversationStore } from "../features/conversation/model/conversation-store";
import { commands } from "../features/palette/model/command-registry";
import { useShellStore } from "../features/shell/model/shell-store";

/** Open the native-glass palette; `false` means fall back to the CSS one. */
async function openNativePalette(): Promise<boolean> {
	try {
		const { isTauriHost, openGlassOverlay } = await import("../bridge");
		return isTauriHost ? await openGlassOverlay() : false;
	} catch {
		return false;
	}
}

/** The views in shortcut order: Ctrl 1 / 2 / 3. */
const SHORTCUT_VIEWS: readonly View[] = ["conversation", "workspace", "settings"];

/**
 * Every keyboard shortcut the shell owns, in one place.
 *
 * The palette lists `Ctrl N` and `Esc` as shortcuts; before this they were
 * labels with nothing behind them, which is worse than no label — a user who
 * tries the shortcut and sees nothing happen assumes the feature is broken.
 */
export function useShellShortcuts(options: {
	paletteOpen: boolean;
	setPaletteOpen: Dispatch<SetStateAction<boolean>>;
	setView: (view: View) => void;
}): void {
	const { paletteOpen, setPaletteOpen, setView } = options;
	const toggleSidebar = useShellStore((state) => state.toggleSidebar);

	useEffect(() => {
		const onKey = (event: KeyboardEvent): void => {
			if (
				event.defaultPrevented ||
				event.isComposing ||
				(event.target instanceof Element && event.target.closest("dialog[open]"))
			) {
				return;
			}
			const meta = event.ctrlKey || event.metaKey;
			if (!meta) {
				if (event.key === "Escape") {
					if (paletteOpen) {
						event.preventDefault();
						setPaletteOpen(false);
						return;
					}
					// Escape aborts a running turn, which is the muscle memory every
					// terminal agent trains — but only while one is running, and only
					// when the engine says it can be interrupted.
					const state = useConversationStore.getState();
					const interrupt = gateOf(useCapabilityStore.getState().capabilities, "interrupt");
					if (canAbort(state) && interrupt.enabled) {
						event.preventDefault();
						void state.abort();
					}
				}
				return;
			}

			const key = event.key.toLowerCase();
			if (key === "k") {
				event.preventDefault();
				// The palette opens on native glass when the host can draw it: the
				// overlay is already a command search with real wallpaper
				// refraction, so no second window or capture is created. When it
				// cannot open, the in-window CSS palette takes over.
				if (paletteOpen) {
					setPaletteOpen(false);
					return;
				}
				void openNativePalette().then((opened) => {
					if (!opened) setPaletteOpen(true);
				});
				return;
			}
			if (key === "n") {
				event.preventDefault();
				// Routed through the registry rather than a second copy: the palette
				// entry owns the behaviour, so the shortcut cannot drift from it.
				void commands.run("session.new");
				return;
			}
			if (key === "b") {
				event.preventDefault();
				toggleSidebar();
				return;
			}
			if (key === "j") {
				event.preventDefault();
				document.getElementById("conversation-input")?.focus();
				return;
			}
			if (key === ",") {
				event.preventDefault();
				setView("settings");
				return;
			}
			const index = ["1", "2", "3"].indexOf(key);
			if (index !== -1) {
				event.preventDefault();
				const target = SHORTCUT_VIEWS[index];
				if (target) setView(target);
			}
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [paletteOpen, setPaletteOpen, setView, toggleSidebar]);
}
