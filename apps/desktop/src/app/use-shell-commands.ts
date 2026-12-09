import { useThemeStore } from "@minds/ui";
import { useEffect, useRef } from "react";
import {
	glassOverlayAvailable,
	isTauriHost,
	logFromRenderer,
	openGlassOverlay,
	switchModel,
} from "../bridge";
import type { View } from "../components/nav-rail";
import { useConversationStore } from "../features/conversation/model/conversation-store";
import { registerDefaultCommands } from "../features/palette/model/default-commands";
import { registerDynamicCommands } from "../features/palette/model/dynamic-commands";
import { useSessionListStore } from "../features/sessions/model/session-list-store";
import { useSettingsFocusStore } from "../features/settings/model/settings-focus";
import { useShellStore } from "../features/shell/model/shell-store";
import { useWorkspaceStore } from "../features/workspace/model/workspace-store";

/**
 * Register everything the command palette can do.
 *
 * The palette itself knows nothing about the app: it asks the registry, and the
 * registry is filled here. Static commands are registered once; sessions,
 * models, folders and settings groups come from live sources, so nothing has
 * to re-register when one of them appears.
 */
export function useShellCommands(options: {
	runtimeId: string | null;
	setPaletteOpen: (open: boolean) => void;
	setView: (view: View) => void;
	startNewTask: () => void;
}): void {
	const { runtimeId, setPaletteOpen, setView, startNewTask } = options;

	const setTheme = useThemeStore((state) => state.setMode);
	const toggleSidebar = useShellStore((state) => state.toggleSidebar);
	const switchTo = useConversationStore((state) => state.switchTo);
	const setActiveWorkspace = useWorkspaceStore((state) => state.setActive);
	// `null` until the shell has asked: the palette must not claim the overlay
	// is unavailable while the answer is still on its way.
	const glassAvailable = useRef<boolean | null>(null);

	useEffect(() => {
		let cancelled = false;
		void glassOverlayAvailable().then((available) => {
			if (!cancelled) glassAvailable.current = available;
		});
		return () => {
			cancelled = true;
		};
	}, []);

	useEffect(() => {
		registerDefaultCommands({
			startNewTask,
			openPalette: () => setPaletteOpen(true),
			reloadSessions: () => void useSessionListStore.getState().load(),
			toggleTheme: () => {
				const mode = useThemeStore.getState().mode;
				const next = mode === "dark" ? "light" : mode === "light" ? "system" : "dark";
				setTheme(next);
			},
			toggleSidebar,
			toggleContextPanel: () => {
				const { panelMode, setPanelMode: setMode } = useShellStore.getState();
				const blocked = useConversationStore.getState().pendingRequests.length > 0;
				// `auto` with an empty queue shows nothing, so it counts as closed.
				const open =
					panelMode === "execution" || panelMode === "usage" || (panelMode === "auto" && blocked);
				setMode(open ? "hidden" : blocked ? "auto" : "execution");
			},
			openSettings: (group) => {
				useSettingsFocusStore.getState().open(group);
				setView("settings");
			},
			openGlass: () => {
				void openGlassOverlay().catch((error: unknown) => {
					// The overlay is an extra, not a requirement: a failure here must
					// not disturb the shell, but it is worth a line in the log —
					// otherwise "the glass did not appear" has no explanation.
					void logFromRenderer("error", "glass", `overlay not opened: ${String(error)}`);
				});
			},
			glassUnavailable: () => {
				if (!isTauriHost) return "浏览器预览没有玻璃浮窗";
				return glassAvailable.current === false ? "需要以 MINDS_NATIVE_GLASS=1 启动 Minds" : null;
			},
		});
	}, [setPaletteOpen, setTheme, setView, startNewTask, toggleSidebar]);

	useEffect(() => {
		return registerDynamicCommands({
			openSession: (session) => {
				void switchTo(
					{ sessionId: session.id, cwd: session.cwd, title: session.title },
					runtimeId ?? "omp",
				);
				setView("conversation");
			},
			switchModel: (entry) => {
				const id = useConversationStore.getState().sessionId;
				if (id) void switchModel(id, entry.provider, entry.id);
			},
			openWorkspace: (id) => {
				setActiveWorkspace(id);
				setView("workspace");
			},
			openSettings: (group) => {
				useSettingsFocusStore.getState().open(group);
				setView("settings");
			},
		});
	}, [runtimeId, switchTo, setActiveWorkspace, setView]);
}
