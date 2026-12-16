import type { SessionModel } from "@minds/runtime-contract";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deferred } from "../features/conversation/model/conversation-store.fixture";
import { ModelPicker } from "./model-picker";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("../bridge", async () => ({
	isTauriHost: true,
	modelsSnapshot: async () => [],
	setThinkingLevel: (await import("../bridge/settings")).setThinkingLevel,
	switchModel: vi.fn(),
}));

const model: SessionModel = {
	provider: "fixture",
	modelId: "m",
	modelName: "M",
	thinkingLevel: "auto",
	thinkingLevels: ["auto", "low", "high"],
};
let host: HTMLElement;
let root: Root;
function button(selector: string) {
	const element = host.querySelector<HTMLButtonElement>(selector);
	if (!element) throw new Error(selector);
	return element;
}
const choose = () => act(async () => button("button[aria-pressed]:last-child").click());
beforeEach(async () => {
	vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
	invoke.mockReset();
	host = document.createElement("div");
	document.body.append(host);
	root = createRoot(host);
	await act(async () => root.render(<ModelPicker sessionId="one" model={model} />));
	await act(async () => button("[aria-expanded]").click());
});
afterEach(async () => {
	await act(async () => root.unmount());
	host.remove();
	vi.unstubAllGlobals();
});

it("waits for confirmation and shows the selector actually accepted", async () => {
	const reply = deferred<string>();
	invoke.mockReturnValue(reply.promise);
	await choose();
	expect(invoke).toHaveBeenCalledWith("set_thinking_level", { sessionId: "one", level: "high" });
	expect(host.textContent).toContain("正在切换到高");
	expect(button("[aria-pressed=true]").textContent).toContain("自动");
	expect(button("[aria-pressed=false]").disabled).toBe(true);
	await act(async () => reply.resolve("low"));
	expect(button("[aria-pressed=true]").textContent).toContain("✓ 低");
	expect(host.textContent).toContain("未切换到高");
	expect(button("[aria-expanded]").textContent).toContain("思考·低");
	invoke.mockResolvedValue("high");
	await choose();
	expect(host.textContent).toContain("已切换为高");
	await act(async () => root.render(<ModelPicker sessionId="one" model={{ ...model }} />));
	expect(button("[aria-pressed=true]").textContent).toContain("自动");
});

it("keeps the selection on rejection or invalid confirmation and permits retry", async () => {
	invoke
		.mockRejectedValueOnce({ message: "拒绝" })
		.mockResolvedValueOnce(null)
		.mockResolvedValueOnce("unknown");
	for (const reason of ["拒绝", "有效", "有效"]) {
		await choose();
		expect(host.querySelector("[role=alert]")?.textContent).toContain(reason);
		expect(button("[aria-pressed=true]").textContent).toContain("自动");
		expect(button("[aria-pressed=false]").disabled).toBe(false);
	}
});

it("ignores late replies from a previous session", async () => {
	const reply = deferred<string>();
	invoke.mockReturnValue(reply.promise);
	await choose();
	await act(async () => root.render(<ModelPicker sessionId="two" model={model} />));
	await act(async () => reply.resolve("high"));
	expect(button("[aria-expanded]").textContent).toContain("自动");
});
