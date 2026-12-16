import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovalPolicy, PolicyMode } from "../../../bridge/approval";
import { ApprovalBadge } from "../../../components/approval-badge";
import { reduceConversation } from "../../conversation/model/conversation-state";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { commands } from "../../palette/model/command-registry";
import { useApprovalPolicyStore } from "../model/approval-policy-store";
import { ApprovalSection } from "./approval-section";

const invoke = vi.hoisted(() =>
	vi.fn<
		(command: string, params?: { sessionId?: string; next?: ApprovalPolicy }) => Promise<unknown>
	>(),
);
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("../../../bridge/host", () => ({ isTauriHost: true }));

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

function Header() {
	const mode = useApprovalPolicyStore((s) => s.policy.mode);
	return <ApprovalBadge mode={mode} />;
}

let container: HTMLElement;
let root: Root;
let saved: PolicyMode;
let current: unknown;
const reconnect = vi.fn<() => boolean>();
const start = vi.fn<() => void>();
const answer = vi.fn<() => Promise<void>>();
const abort = vi.fn<() => Promise<void>>();

function button(label: string) {
	const found = Array.from(container.querySelectorAll("button")).find(
		(b) => b.getAttribute("aria-label") === label || b.textContent === label,
	);
	if (!found) throw new Error(`找不到按钮 ${label}`);
	return found;
}

async function click(label: string) {
	await act(async () => {
		button(label).click();
	});
}

beforeEach(() => {
	vi.resetAllMocks();
	localStorage.clear();
	saved = "ask-before-write";
	current = "ask-before-write";
	invoke.mockImplementation(async (command, params) => {
		switch (command) {
			case "approval_policy":
				return {
					mode: saved,
					rules: { presetVersion: 1, customized: false, rules: [] },
					hooks: [],
				};
			case "session_snapshot":
				return { sessionId: params?.sessionId, status: "ready", approvalMode: current };
			case "set_approval_policy":
				if (!params?.next) throw new Error("missing policy");
				saved = params.next.mode;
				return params.next;
			default:
				throw new Error(command);
		}
	});
	commands.register({ id: "session.new", title: "新建任务", group: "会话", run: start });
	useApprovalPolicyStore.setState(useApprovalPolicyStore.getInitialState(), true);
	reconnect.mockImplementation(() => {
		current = saved;
		useConversationStore.setState({ retry: async () => {}, phase: "ready" });
		return true;
	});
	useConversationStore.setState({ sessionId: "s", phase: "ready", answer, abort, reconnect });
	container = document.createElement("div");
	document.body.appendChild(container);
	root = createRoot(container);
});

afterEach(async () => {
	await act(async () => {
		root.unmount();
	});
	commands.clear();
	container.remove();
	useConversationStore.setState(useConversationStore.getInitialState(), true);
});

describe("live approval status", () => {
	it("requires a second choice for full access and leaves active work and pending questions alone", async () => {
		useConversationStore.setState({
			phase: "awaiting-input",
			pendingRequests: [
				{ kind: "confirm", requestId: "r", title: "确认", message: null, timeoutMs: null },
			],
		});
		await act(async () => {
			root.render(<Header />);
		});
		await click("修改前询问");
		await click("完全访问");
		expect(invoke.mock.calls.some(([command]) => command === "set_approval_policy")).toBe(false);
		await click("取消");
		expect(saved).toBe("ask-before-write");
		await click("完全访问");
		await click("确认开启完全访问");
		expect(saved).toBe("yolo");
		expect(button("当前修改前询问 · 待切换").title).toContain("本轮结束后自动切换到「完全访问」");
		await click("当前修改前询问 · 待切换");
		expect(container.textContent).toContain("已有请求仍需你处理");
		expect(reconnect).not.toHaveBeenCalled();
		await act(async () => {
			useConversationStore.setState({ phase: "streaming", pendingRequests: [] });
		});
		expect(reconnect).not.toHaveBeenCalled();
		expect(start).not.toHaveBeenCalled();
		expect(answer).not.toHaveBeenCalled();
		expect(abort).not.toHaveBeenCalled();
		await act(async () => {
			useConversationStore.setState((state) => {
				const started = reduceConversation(state, { type: "turn-started", turnId: "t" });
				const running = reduceConversation(started, {
					type: "tool-call",
					event: { phase: "started", tool: "read", callId: "c" },
				});
				// Aborting a turn need not produce a closing frame for every call.
				return reduceConversation(running, {
					type: "turn-yielded",
					turnId: "t",
					status: "aborted",
					usage: null,
				});
			});
		});
		expect(reconnect).toHaveBeenCalledTimes(1);
		expect(start).not.toHaveBeenCalled();
		expect(useConversationStore.getState().sessionId).toBe("s");
		expect(button("完全访问").title).toContain("当前对话使用");
	});

	it("switches both ways in place and does not start a new task", async () => {
		await act(async () => {
			root.render(<Header />);
		});
		await click("修改前询问");
		await click("完全访问");
		await click("确认开启完全访问");
		expect(button("完全访问").title).toContain("当前对话使用");
		await click("完全访问");
		await click("只读");
		expect(button("只读").title).toContain("当前对话使用");
		expect(reconnect).toHaveBeenCalledTimes(2);
		expect(start).not.toHaveBeenCalled();
		expect(useConversationStore.getState().sessionId).toBe("s");
	});

	it("cancels a queued switch when the user returns to the running mode", async () => {
		useConversationStore.setState({ phase: "streaming" });
		await act(async () => {
			root.render(<Header />);
		});
		await click("修改前询问");
		await click("完全访问");
		await click("确认开启完全访问");
		await click("当前修改前询问 · 待切换");
		await click("修改前询问");
		await act(async () => {
			useConversationStore.setState({ phase: "settled" });
		});
		expect(saved).toBe("ask-before-write");
		expect(reconnect).not.toHaveBeenCalled();
	});

	it("does not interrupt the current session if saving fails", async () => {
		await act(async () => {
			root.render(<Header />);
		});
		await click("修改前询问");
		await click("完全访问");
		invoke.mockRejectedValueOnce(new Error("save"));
		await click("确认开启完全访问");
		expect(reconnect).not.toHaveBeenCalled();
		expect(saved).toBe("ask-before-write");
		expect(container.textContent).toContain("未保存");
	});

	it("warns about a recovered full-access session even when new tasks are read-only", async () => {
		current = "yolo";
		saved = "read-only";
		await act(async () => {
			root.render(<ApprovalSection runtimeConfig="other" />);
		});
		expect(container.textContent).toContain("当前对话仍为「完全访问」");
		expect(container.textContent).toContain("受限文件夹");
		expect(button("只读").getAttribute("aria-pressed")).toBe("true");
		expect(container.textContent).not.toContain("--approval-mode");
		expect(start).not.toHaveBeenCalled();
	});

	it("does not substitute a saved mode for a malformed snapshot and offers a retry", async () => {
		saved = "yolo";
		current = "unknown";
		await act(async () => {
			root.render(<Header />);
		});
		await click("权限未确认");
		expect(container.textContent).toContain("无法确认当前对话");
		current = "ask-before-write";
		await click("重新读取");
		expect(button("当前修改前询问 · 待切换").title).toContain("完全访问");
	});
});
