import { useCallback } from "react";
import { useCapability } from "../../conversation/model/capability-store";
import { type ContextPanelMode, useShellStore } from "./shell-store";
import { useLayoutTier } from "./use-layout-tier";

export function panelVisible(mode: ContextPanelMode, pending: boolean) {
	return mode === "execution" || mode === "usage" || (mode === "auto" && pending);
}

/** On small screens the two side panels trade places. The transcript, input
 * and stop control always retain their own space. Keep the preferred sidebar
 * state intact so resolving the request restores exactly the previous layout. */
export function useWorkbenchLayout(inConversation: boolean, count: number) {
	const mode = useShellStore((state) => state.panelMode);
	const collapsed = useShellStore((state) => state.sidebarCollapsed);
	const requests = useCapability("uiRequests");
	const narrow = useLayoutTier() === "narrow";
	const showPanel = inConversation && panelVisible(mode, count > 0 && requests.enabled);
	const temporary = narrow && showPanel;
	const toggleSidebar = useCallback(() => {
		const shell = useShellStore.getState();
		if (temporary) {
			shell.setPanelMode("hidden");
			shell.setSidebarCollapsed(false);
		} else shell.toggleSidebar();
	}, [temporary]);
	return { sidebarCollapsed: collapsed || temporary, toggleSidebar };
}
