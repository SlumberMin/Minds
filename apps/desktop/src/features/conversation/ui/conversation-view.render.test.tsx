import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { type ConversationMessage, initialConversationState } from "../model/conversation-state";
import { useConversationStore } from "../model/conversation-store";
import type { ToolCallEntry } from "../model/tool-call-state";
import { ConversationView } from "./conversation-view";

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

function message(
	seq: number,
	text: string,
	props: Partial<ConversationMessage> = {},
): ConversationMessage {
	return {
		id: String(seq),
		seq,
		role: "assistant",
		text,
		reasoning: "",
		status: "streaming",
		turnId: null,
		parentId: null,
		...props,
	};
}

function call(seq: number, tool: string, props: Partial<ToolCallEntry> = {}): ToolCallEntry {
	return {
		id: String(seq),
		seq,
		tool,
		input: { path: `src/${seq}.ts` },
		output: `输出内容${seq}`,
		phase: "finished",
		startedAt: null,
		finishedAt: null,
		lastActivityAt: null,
		error: null,
		exitCode: null,
		pendingRequestId: null,
		turnId: null,
		retryCount: 0,
		...props,
	};
}

let host: HTMLElement;
let root: Root;
const onOpenPath = vi.fn();
const disclosure = () => host.querySelector<HTMLButtonElement>('button[aria-label*="活动详情"]');
const carets = () => host.querySelectorAll('article [class~="motion-safe:animate-pulse"]');

beforeEach(() => {
	host = document.createElement("div");
	document.body.append(host);
	root = createRoot(host);
	useConversationStore.setState({
		...initialConversationState,
		phase: "streaming",
		sessionId: "s",
	});
});

afterEach(async () => {
	await act(() => root.unmount());
	host.remove();
	useConversationStore.setState(useConversationStore.getInitialState());
	onOpenPath.mockClear();
	vi.restoreAllMocks();
});

async function render() {
	await act(async () => root.render(<ConversationView readOnly onOpenPath={onOpenPath} />));
	await act(async () => vi.dynamicImportSettled());
}

it("keeps a whole long question, its result and its last reply while folding mixed activity", async () => {
	const toolCalls = Array.from({ length: 60 }, (_, i) => call(10 + i, "read"));
	toolCalls.push(
		call(71, "grep"),
		call(72, "glob"),
		call(73, "edit", {
			input: { paths: ["a.ts", "b.ts", "c.ts", "extra.ts"] },
		}),
	);
	useConversationStore.setState({
		phase: "settled",
		toolCalls,
		messages: [
			message(1, "检查项目", { role: "user" }),
			message(2, "先看看入口", { reasoning: "第一段思考" }),
			message(70, "", { reasoning: "第二段思考" }),
			message(74, "最终回答", { reasoning: "最后的思考" }),
		],
	});
	await render();
	expect(host.textContent).toContain("检查项目");
	expect(disclosure()?.textContent).toContain(
		"读取文件 60 次 · 搜索内容 1 次 · 查找文件 1 次 · 修改文件 1 次",
	);
	expect(host.textContent).not.toMatch(/先看看入口|段思考|最后的思考|输出内容/);
	expect(host.textContent).toContain("最终回答");
	expect(host.textContent).toContain("本回合改动");
	expect(host.textContent).not.toContain("extra.ts");
	await act(() =>
		[...host.querySelectorAll("button")]
			.find((node) => node.textContent.includes("查看其余"))
			?.click(),
	);
	expect(host.textContent).toContain("extra.ts");
	expect(carets()).toHaveLength(0);
	await act(() => disclosure()?.click());
	expect(host.textContent).toMatch(/第一段思考.*先看看入口.*第二段思考.*最后的思考.*最终回答/s);
	const tool = [...host.querySelectorAll("button")].find((node) =>
		node.textContent.includes("src/10.ts"),
	);
	await act(() => tool?.click());
	expect(host.textContent).toContain("输出内容10");
	expect(host.textContent).toContain("输入参数");
	await act(() =>
		[...host.querySelectorAll("button")].find((node) => node.textContent === "打开")?.click(),
	);
	expect(onOpenPath).toHaveBeenCalledWith("src/10.ts", "file");
});

it("shows the most recently active tool, leaves failures and approval visible, and retires stale carets", async () => {
	const messages = [
		message(1, "旧问题", { role: "user" }),
		message(2, "上一轮"),
		message(3, "新问题", { role: "user" }),
		message(4, "正在检查"),
		message(5, "系统提醒", { role: "system" }),
		message(6, "不完整", { status: "error" }),
	];
	useConversationStore.setState({
		messages,
		toolCalls: [
			call(7, "read", { error: "文件不存在" }),
			call(8, "edit", { phase: "requires-action" }),
			call(9, "grep", { phase: "updated", input: { pattern: "入口" }, lastActivityAt: 42 }),
			call(10, "glob", { phase: "started", lastActivityAt: 30 }),
		],
	});
	await render();
	expect(host.textContent).toMatch(/上一轮.*新问题.*系统提醒.*不完整.*文件不存在.*等待你确认/s);
	expect(disclosure()?.textContent).toContain("正在搜索内容 入口");
	await act(() => disclosure()?.click());
	expect(carets()).toHaveLength(0);
	await act(() =>
		useConversationStore.setState({ messages: [...messages, message(11, "正在回答")] }),
	);
	expect(carets()).toHaveLength(1);
	expect(carets()[0]?.closest("p")?.textContent).toContain("正在回答");
	await act(() => useConversationStore.setState({ phase: "awaiting-input" }));
	expect(carets()).toHaveLength(0);
});

it("retains the read-only transcript and prioritises the error in a bounded notice list", async () => {
	useConversationStore.setState({
		messages: [message(1, "已有记录")],
		phase: "failed",
		stopReason: "crashed",
		notices: [
			{ id: 1, message: "连接错误", level: "error", code: null },
			{ id: 2, message: "其他通知", level: "info", code: null },
		],
	});
	await render();
	expect(host.textContent).toMatch(/AI 引擎意外退出.*连接错误.*已有记录/s);
	expect(host.textContent).not.toMatch(/其他通知|crashed|unknown/);
	await act(() => host.querySelector<HTMLButtonElement>("button[aria-expanded]")?.click());
	expect(host.textContent).toContain("其他通知");
	await act(() => useConversationStore.setState({ stopReason: null, error: "unknown" }));
	expect(host.textContent).toContain("连接已中断");
});

it("uses one scroll element for virtual rows, further pages and jumping to the last question", async () => {
	vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
	vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(180);
	vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(function (this: Element) {
		return Number.parseFloat(
			this.querySelector<HTMLElement>("[style*=height]")?.style.height ?? "0",
		);
	});
	const messages = Array.from({ length: 162 }, (_, i) =>
		message(i, `问题-${i}。`, { role: "user" }),
	);
	messages.push(message(162, "", { reasoning: "这段思考可以展开" }));
	useConversationStore.setState({ messages });
	await render();
	const viewport = host.querySelector<HTMLElement>(".overflow-y-auto");
	if (!viewport) throw new Error("missing viewport");
	expect(host.querySelectorAll(".overflow-y-auto")).toHaveLength(1);
	const scroll = (top: number) =>
		act(() => {
			viewport.scrollTop = top;
			viewport.dispatchEvent(new Event("scroll"));
		});
	await scroll(viewport.scrollTop);
	expect(host.textContent).toContain("问题-161。");
	expect(host.querySelectorAll("article").length).toBeLessThan(50);
	await act(() => disclosure()?.click());
	expect(host.textContent).toContain("这段思考可以展开");
	for (const hidden of [112, 62, 12]) {
		await scroll(0);
		const more = [...host.querySelectorAll("button")].find((node) =>
			node.textContent.includes("加载更早"),
		);
		expect(more?.textContent).toContain(`${hidden} 轮`);
		await act(() => more?.click());
		expect(viewport.scrollTop).toBeGreaterThan(0);
	}
	await scroll(0);
	expect(host.textContent).toContain("问题-0。");
	await act(() =>
		useConversationStore.setState({ messages: [...messages, message(163, "新回复")] }),
	);
	expect(host.textContent).toContain("问题-0。");
	await act(() => host.querySelector<HTMLButtonElement>('button[aria-label="回到最新"]')?.click());
	await scroll(viewport.scrollTop);
	expect(host.textContent).toContain("新回复");
	expect(host.textContent).toContain("这段思考可以展开");
	expect(carets()).toHaveLength(1);
	await act(() => useConversationStore.setState({ sessionId: "different" }));
	expect(host.textContent).not.toContain("这段思考可以展开");
});

it("offers one primary action while a task is running, then restores send", async () => {
	useConversationStore.setState({ messages: [message(1, "正在回复")] });
	await act(async () => root.render(<ConversationView />));
	await act(async () => vi.dynamicImportSettled());
	const form = host.querySelector("form");
	expect(form?.textContent).toContain("停止");
	expect(form?.querySelector('button[type="submit"]')).toBeNull();
	await act(async () =>
		useConversationStore.setState({ phase: "settled", lastTurnStatus: "completed" }),
	);
	expect(form?.textContent).not.toContain("停止");
	expect(form?.querySelector('button[type="submit"]')).toBeTruthy();
});
