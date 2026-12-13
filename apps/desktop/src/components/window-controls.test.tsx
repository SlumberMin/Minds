import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WindowControls } from "./window-controls";

const host = vi.hoisted(() => ({
	isTauriHost: true,
	windowControl: vi.fn(),
	trayAvailable: vi.fn<() => Promise<boolean>>(),
	hideToTray: vi.fn<() => Promise<boolean>>(),
}));
vi.mock("../bridge", () => host);
vi.mock("../bridge/tray", () => host);

let header: HTMLElement;
let root: Root;

beforeEach(() => {
	vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
	vi.resetAllMocks();
	host.isTauriHost = true;
	host.trayAvailable.mockResolvedValue(true);
	header = document.createElement("header");
	document.body.appendChild(header);
	root = createRoot(header);
});

afterEach(async () => {
	await act(async () => root.unmount());
	header.remove();
	vi.unstubAllGlobals();
});

async function render() {
	await act(async () => root.render(<WindowControls />));
}

function button(label: string) {
	const result = header.querySelector<HTMLButtonElement>(`button[aria-label^="${label}"]`);
	if (!result) throw new Error(`找不到按钮 ${label}`);
	return result;
}

it("keeps the browser preview free of native controls", async () => {
	host.isTauriHost = false;
	await render();
	expect(header.childElementCount).toBe(0);
	expect(host.trayAvailable).not.toHaveBeenCalled();
});

it("keeps minimize, Snap and close independent when no tray is available", async () => {
	host.trayAvailable.mockResolvedValue(false);
	await render();
	const unavailable = button("系统托盘不可用");
	expect(unavailable.disabled).toBe(true);
	expect(unavailable.title).toContain("最小化");
	unavailable.click();
	button("最小化").click();
	expect(button("最大化或还原").id).toBe("window-maximize");
	button("关闭").click();
	expect(host.windowControl.mock.calls).toEqual([["minimize"], ["close"]]);
	expect(host.hideToTray).not.toHaveBeenCalled();
});

it("explains background running, blocks repeat clicks and leaves X unchanged", async () => {
	let finish!: (hidden: boolean) => void;
	host.hideToTray.mockReturnValue(
		new Promise((resolve) => {
			finish = resolve;
		}),
	);
	await render();
	const hide = button("隐藏到托盘");
	expect(hide.title).toContain("后台继续运行");
	expect(hide.title).toContain("显示主窗口");
	await act(async () => {
		hide.click();
		hide.click();
	});
	expect(hide.disabled).toBe(true);
	expect(host.hideToTray).toHaveBeenCalledTimes(1);
	expect(host.windowControl).not.toHaveBeenCalled();
	await act(async () => finish(true));
	expect(hide.disabled).toBe(false);
	button("关闭").click();
	expect(host.windowControl).toHaveBeenCalledExactlyOnceWith("close");
});

it("keeps the window usable if the tray disappears or the host fails", async () => {
	host.hideToTray
		.mockResolvedValueOnce(false)
		.mockRejectedValueOnce("native failure")
		.mockResolvedValueOnce(true);
	await render();
	const hide = button("隐藏到托盘");
	await act(async () => hide.click());
	expect(header.querySelector('[role="alert"]')?.textContent).toContain("最小化");
	await act(async () => hide.click());
	expect(header.querySelector('[role="alert"]')?.textContent).toContain("重试");
	await act(async () => hide.click());
	expect(header.querySelector('[role="alert"]')).toBeNull();
	expect(host.windowControl).not.toHaveBeenCalled();
});
