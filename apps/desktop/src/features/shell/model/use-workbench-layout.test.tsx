import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { useShellStore } from "./shell-store";
import { useLayoutTier } from "./use-layout-tier";
import { useWorkbenchLayout } from "./use-workbench-layout";

vi.mock("./use-layout-tier", () => ({ useLayoutTier: vi.fn() }));

afterEach(() => {
	useShellStore.setState(useShellStore.getInitialState(), true);
	vi.unstubAllGlobals();
});

function Layout({ conversation, count }: { conversation: boolean; count: number }) {
	const layout = useWorkbenchLayout(conversation, count);
	return (
		<button type="button" onClick={layout.toggleSidebar}>
			{layout.sidebarCollapsed ? "展开" : "收起"}
		</button>
	);
}

it("reserves space for pending work only in a narrow conversation and remembers the sidebar preference", async () => {
	vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
	const container = document.createElement("div");
	const root = createRoot(container);
	async function render(count: number, conversation = true) {
		await act(async () => root.render(<Layout conversation={conversation} count={count} />));
		return container.textContent;
	}
	try {
		vi.mocked(useLayoutTier).mockReturnValue("narrow");
		expect(await render(0)).toBe("收起");
		expect(await render(1)).toBe("展开");
		expect(useShellStore.getState().sidebarCollapsed).toBe(false);
		expect(await render(1, false)).toBe("收起");
		expect(await render(0)).toBe("收起");
		vi.mocked(useLayoutTier).mockReturnValue("medium");
		expect(await render(1)).toBe("收起");
		vi.mocked(useLayoutTier).mockReturnValue("narrow");
		expect(await render(1)).toBe("展开");
		await act(async () => container.querySelector("button")?.click());
		expect(useShellStore.getState().panelMode).toBe("hidden");
		expect(container.textContent).toBe("收起");
		await act(async () => useShellStore.getState().setSidebarCollapsed(true));
		expect(await render(0)).toBe("展开");
	} finally {
		await act(async () => root.unmount());
	}
});
