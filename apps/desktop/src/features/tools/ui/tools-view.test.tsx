import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { parseExecution, parseManifest } from "../../../bridge/tools-parse";
import { parseResult } from "../../../bridge/tools-result";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { executeTool } from "../api/tools-api";
import fixture from "../api/tools-fixture.json";
import { useToolsStore } from "../model/tools-store";
import { ToolsView } from "./tools-view";

vi.mock("../../../bridge/tools", async (original) => ({
	...(await original<typeof import("../../../bridge/tools")>()),
	executeTool: vi.fn(),
}));

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

const file = parseManifest(
	{
		...fixture.manifest,
		id: "file_info",
		name: "file_info",
		executor: { type: "native", function: "file_info" },
		inputSchema: {
			type: "object",
			properties: { path: { type: "string" }, compute_hash: { type: "boolean" } },
			required: ["path"],
		},
	},
	"file",
);
const lookup = parseManifest(
	{ ...fixture.manifest, id: "web_search", executor: { type: "native", function: "web_search" } },
	"lookup",
);

describe("工具箱", () => {
	let container: HTMLElement;
	let root: Root;
	const button = (label: string) => {
		const target = [...container.querySelectorAll("button")].find((item) =>
			item.textContent?.includes(label),
		);
		if (!target) throw new Error(label);
		return target;
	};
	const change = async (label: string, value: string) => {
		const el = container.querySelector<HTMLInputElement | HTMLSelectElement>(
			`[aria-label="${label}"]`,
		);
		if (!el) throw new Error(label);
		await act(async () => {
			Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), "value")?.set?.call(el, value);
			el.dispatchEvent(new Event(el.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
		});
	};
	beforeEach(async () => {
		vi.resetAllMocks();
		useToolsStore.setState({
			tools: [file, lookup],
			executions: [parseExecution(fixture.execution, "execution")],
		});
		useConversationStore.setState({ sessionId: "B", phase: "ready" });
		container = document.createElement("div");
		document.body.append(container);
		root = createRoot(container);
		await act(async () => root.render(<ToolsView />));
	});
	afterEach(async () => {
		await act(async () => root.unmount());
		container.remove();
		useToolsStore.setState(useToolsStore.getInitialState(), true);
		useConversationStore.setState({ sessionId: null, phase: "idle" });
	});

	it("validates the form, keeps the draft on history visits and sends typed inputs to the active conversation", async () => {
		await act(async () => button("查看文件信息").click());
		expect(container.querySelector("textarea")).toBeNull();
		await act(async () => button("运行工具").click());
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("文件路径");
		expect(executeTool).not.toHaveBeenCalled();
		await change("文件路径", "docs/readme.txt");
		await change("计算文件校验值", "false");
		await act(async () => button("使用记录").click());
		expect(container.textContent).toContain("超时");
		await act(async () => button("使用工具").click());
		vi.mocked(executeTool).mockResolvedValue(parseResult(fixture.failure));
		await act(async () => button("运行工具").click());
		expect(executeTool).toHaveBeenCalledExactlyOnceWith(
			"file_info",
			{ path: "docs/readme.txt", compute_hash: false },
			"B",
		);
		expect(container.textContent).toContain("没有获得权限");
		expect(container.textContent).not.toContain("permission_denied");
	});

	it("shows unavailable native search without running it, and clears empty searches", async () => {
		await change("搜索工具", "搜索网页");
		await act(async () => button("搜索网页").click());
		expect(container.textContent).toContain("只能返回示例数据");
		expect(container.querySelector('[aria-label="运行工具"]')).toBeNull();
		await change("搜索工具", "unmatched");
		expect(container.textContent).toContain("没有匹配的工具");
		await act(async () => button("清除筛选").click());
		expect(button("查看文件信息")).toBeDefined();
		expect(executeTool).not.toHaveBeenCalled();
	});

	it("separates late results and history errors from the current tool", async () => {
		let finish: ((result: Awaited<ReturnType<typeof executeTool>>) => void) | undefined;
		const pending = new Promise<Awaited<ReturnType<typeof executeTool>>>((resolve) => {
			finish = resolve;
		});
		vi.mocked(executeTool).mockReturnValueOnce(pending);
		await act(async () => button("查看文件信息").click());
		await change("文件路径", "a");
		await act(async () => button("运行工具").click());
		await act(async () => button("搜索网页").click());
		await act(async () => finish?.(parseResult(fixture.failure)));
		expect(container.textContent).not.toContain("没有获得权限");
		await act(async () => useToolsStore.setState({ historyError: "unreadable" }));
		await act(async () => button("使用记录").click());
		expect(container.textContent).toContain("无法读取工具使用记录");
		expect(container.textContent).not.toContain("还没有工具使用记录");
	});
});
