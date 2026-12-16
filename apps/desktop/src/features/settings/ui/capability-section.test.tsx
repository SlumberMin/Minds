import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CapabilitySection } from "./capability-section";

const invoke = vi.hoisted(() => vi.fn<(command: string, args?: unknown) => Promise<unknown>>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("../../../bridge", async () => ({
	...(await import("../../../bridge/capability")),
	isTauriHost: true,
}));

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

function item(state: string, id = "context7") {
	return {
		manifest: { id, name: id, kind: "mcp", policy: { summary: "测试" } },
		status: { state, check: "live-test", reason: state === "unsupported" ? "未集成" : "请求失败" },
	};
}

let container: HTMLElement;
let root: Root;

async function render() {
	await act(async () => {
		root.render(<CapabilitySection />);
	});
}

function button(label: string) {
	const found = [...container.querySelectorAll("button")].find((b) => b.textContent === label);
	if (!found) throw new Error(`找不到按钮 ${label}`);
	return found;
}

describe("capability center", () => {
	beforeEach(() => {
		invoke.mockReset();
		container = document.createElement("div");
		document.body.append(container);
		root = createRoot(container);
		vi.spyOn(window, "matchMedia").mockReturnValue({ matches: true } as MediaQueryList);
	});

	afterEach(async () => {
		await act(async () => {
			root.unmount();
		});
		container.remove();
		vi.restoreAllMocks();
	});

	it("allows re-enabling a disabled installation, without promoting it to ready", async () => {
		invoke.mockResolvedValueOnce([item("disabled")]).mockResolvedValueOnce([item("installed")]);
		await render();
		const toggle = container.querySelector<HTMLButtonElement>('[role="switch"]');
		expect(toggle?.getAttribute("aria-checked")).toBe("false");
		expect(button("验证").disabled).toBe(true);
		await act(async () => {
			toggle?.click();
		});
		expect(invoke).toHaveBeenLastCalledWith("capability_set_enabled", {
			id: "context7",
			enabled: true,
		});
		expect(container.textContent).toContain("待验证");
		expect(button("验证").disabled).toBe(false);
	});

	it("does not offer a switch for a missing install or verification for OpenUI", async () => {
		invoke.mockResolvedValueOnce([item("not-installed"), item("unsupported", "openui")]);
		await render();
		expect(container.querySelector('[role="switch"]')).toBeNull();
		expect(container.querySelector("li:last-child")?.textContent).toContain("不支持验证");
		expect(container.querySelector("li:last-child button")).toBeNull();
		expect(button("安装").disabled).toBe(false);
	});

	it("refreshes a failed probe, shows the reason, and allows retry", async () => {
		invoke
			.mockResolvedValueOnce([item("ready")])
			.mockRejectedValueOnce("请求失败")
			.mockResolvedValueOnce([item("failed")])
			.mockResolvedValueOnce([item("ready")]);
		await render();
		await act(async () => {
			button("验证").click();
		});
		expect(container.textContent).not.toContain("已验证");
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("请求失败");
		expect(container.textContent).toContain("只读调用未通过");
		await act(async () => {
			button("重试验证").click();
		});
		expect(container.textContent).toContain("已验证");
		expect(container.querySelector('[role="alert"]')).toBeNull();
	});

	it("accepts a verified install receipt without repeating the live search", async () => {
		invoke
			.mockResolvedValueOnce([item("not-installed", "anysearch")])
			.mockResolvedValueOnce([item("ready", "anysearch")]);
		await render();
		await act(async () => button("安装").click());
		expect(invoke).toHaveBeenCalledTimes(2);
		expect(invoke).toHaveBeenLastCalledWith("capability_install", { id: "anysearch" });
		expect(container.textContent).toContain("已验证");
	});

	it.each(["button", "unmount"])(
		"cancels an outstanding browser authorization on %s",
		async (source) => {
			let rejectInstall: (reason: string) => void = () => {
				throw new Error("not started");
			};
			invoke
				.mockResolvedValueOnce([item("not-installed")])
				.mockImplementationOnce(
					() =>
						new Promise((_, reject) => {
							rejectInstall = reject;
						}),
				)
				.mockImplementationOnce(async () => {
					rejectInstall("已取消安装");
					return [];
				})
				.mockResolvedValueOnce([item("not-installed")]);
			await render();
			await act(async () => {
				button("安装").click();
				await vi.waitFor(() => expect(invoke).toHaveBeenCalledTimes(2));
			});
			expect(container.textContent).toContain("2 分钟");
			expect(container.textContent).not.toContain("正在验证");
			await act(async () => {
				if (source === "button") button("取消安装").click();
				else root.render(null);
			});
			if (source === "button") {
				expect(container.textContent).toContain("已取消安装");
				expect(button("安装").disabled).toBe(false);
			} else {
				expect(invoke).toHaveBeenCalledTimes(3);
			}
			expect(invoke).toHaveBeenNthCalledWith(3, "capability_install", {
				id: "context7",
				request: { action: "cancel", requestId: expect.any(String) },
			});
		},
	);

	it("offers refresh after a list failure and shows an empty response explicitly", async () => {
		invoke.mockRejectedValueOnce("读取失败").mockResolvedValueOnce([]);
		await render();
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("读取失败");
		await act(async () => {
			button("刷新").click();
		});
		expect(container.textContent).toContain("暂无可用能力");
	});
});
