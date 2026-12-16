import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
	deleteSession,
	locatePath,
	renameSession,
	type SearchHit,
	type SessionSummaryDto,
	searchSessions,
} from "../../../bridge";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { deferred } from "../../conversation/model/conversation-store.fixture";
import { useSessionListStore } from "../../sessions/model/session-list-store";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";
import { SessionSidebar } from "./session-sidebar";

vi.mock("../../../bridge", async (original) => ({
	...(await original<typeof import("../../../bridge")>()),
	isTauriHost: true,
	locatePath: vi.fn(),
	searchSessions: vi.fn(),
	deleteSession: vi.fn(),
	renameSession: vi.fn(),
}));

function session(id: string, cwd: string): SessionSummaryDto {
	return {
		id,
		cwd,
		title: id,
		timestamp: "2026-12-08T00:00:00Z",
		entryCount: 3,
		malformedLines: 0,
		degraded: false,
	};
}

const sessions = [
	session("首页", "D:\\Dev\\Demo"),
	session("子目录", "D:\\Dev\\Demo\\src"),
	session("另一条", "d:/DEV/demo/"),
	session("副本", "C:/Archive/Demo"),
	session("旧记录", ""),
];
const hit: SearchHit = {
	sessionId: "子目录",
	entryId: "m1",
	role: "user",
	matchAt: 0,
	excerpt: "匹配内容",
	timestamp: null,
};
const open = vi.fn();
const mode = vi.fn();
const load = vi.fn();
let container: HTMLElement;
let root: Root;

function button(selector: string) {
	const target = container.querySelector<HTMLButtonElement>(selector);
	if (!target) throw new Error(selector);
	return target;
}

async function click(selector: string) {
	await act(async () => button(selector).click());
}

async function search(value: string) {
	const input = container.querySelector("input[type=search]");
	if (!input) throw new Error("missing search");
	await act(async () => {
		Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set?.call(input, value);
		input.dispatchEvent(new Event("input", { bubbles: true }));
	});
	await act(async () => vi.advanceTimersByTimeAsync(200));
}

beforeEach(async () => {
	vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
	vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
	vi.resetAllMocks();
	vi.mocked(locatePath).mockImplementation(async (path) =>
		path.startsWith("D:")
			? { workspaceId: "project", path: path.endsWith("src") ? "src" : "" }
			: null,
	);
	vi.mocked(searchSessions).mockResolvedValue([]);
	useWorkspaceStore.setState({ workspaces: [{ id: "project", name: "Demo" }] });
	useConversationStore.setState({ sessionId: "首页", phase: "streaming", switchTo: open });
	useSessionListStore.setState({ phase: "ready", sessions, load, collapsed: new Set() });
	container = document.createElement("div");
	document.body.append(container);
	root = createRoot(container);
	await act(async () => {
		root.render(
			<SessionSidebar mode="list" runtimeId="test" onModeChange={mode} onShowUsage={vi.fn()} />,
		);
	});
});

afterEach(async () => {
	await act(async () => root.unmount());
	container.remove();
	useConversationStore.setState(useConversationStore.getInitialState(), true);
	useWorkspaceStore.setState(useWorkspaceStore.getInitialState(), true);
	useSessionListStore.setState(useSessionListStore.getInitialState(), true);
	vi.restoreAllMocks();
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

it("resolves each directory once and keeps separate paths and row actions for same-name folders", async () => {
	expect(locatePath).toHaveBeenCalledTimes(3);
	expect(container.querySelectorAll("section")).toHaveLength(3);
	expect(container.querySelector("h3")?.textContent).toContain("D:\\Dev\\Demo");
	expect(container.textContent).toContain("C:/Archive/Demo");
	expect(button('[aria-current="true"]').textContent).toContain("运行中");
	await click("h3 button");
	expect(container.textContent).not.toContain("子目录");
	expect(container.textContent).toContain("副本");
	await act(async () => useSessionListStore.setState({ sessions: [...sessions] }));
	expect(locatePath).toHaveBeenCalledTimes(3);
	expect(button("h3 button").getAttribute("aria-expanded")).toBe("false");

	await click('[aria-label="查看「副本」的分支"]');
	expect(open).toHaveBeenCalledWith(
		{ sessionId: "副本", cwd: "C:/Archive/Demo", title: "副本" },
		"test",
	);
	expect(mode).toHaveBeenCalledWith("branches");
	await click('button[title^="旧记录"]');
	expect(open).toHaveBeenCalledWith({ sessionId: "旧记录", cwd: null, title: "旧记录" }, "test");
	await click('[aria-label="删除「副本」"]');
	expect(deleteSession).not.toHaveBeenCalled();
	await click('[aria-label="确认删除「副本」"]');
	expect(deleteSession).toHaveBeenCalledWith("副本");
	await click('[aria-label="重命名「副本」"]');
	expect(container.querySelector('input[id^="rename-"]')).toBeTruthy();
	expect(renameSession).not.toHaveBeenCalled();
});

it("reveals an externally selected row in a collapsed workspace and can locate it during a search", async () => {
	const scroll = vi.spyOn(Element.prototype, "scrollIntoView");
	await click('button[title="C:/Archive/Demo"]');
	await search("旧记录");
	await act(async () => useConversationStore.setState({ sessionId: "副本" }));
	expect(button('[aria-current="true"]').textContent).toContain("副本");
	expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
	await click('button[title="C:/Archive/Demo"]');
	await search("旧记录");
	expect(container.querySelector('[aria-current="true"]')).toBeNull();
	await click('[aria-label="定位当前对话"]');
	expect(button('[aria-current="true"]').textContent).toContain("副本");
	expect(container.querySelector<HTMLInputElement>('input[type="search"]')?.value).toBe("");
});

it("locates a new conversation only after it enters the index, even when its folder lookup fails", async () => {
	await act(async () => useConversationStore.setState({ sessionId: "新对话" }));
	expect(button('[aria-label="定位当前对话"]').disabled).toBe(true);
	expect(container.querySelector('[aria-current="true"]')).toBeNull();
	vi.mocked(locatePath).mockRejectedValueOnce(new Error("unavailable"));
	await act(async () =>
		useSessionListStore.setState({
			sessions: [...sessions, { ...session("新对话", "/local/独立目录"), degraded: true }],
		}),
	);
	expect(button('[aria-label="定位当前对话"]').disabled).toBe(false);
	expect(container.textContent).toContain("独立目录");
	expect(button('[aria-current="true"]').textContent).toContain("部分记录无法读取");
});

it("temporarily opens search matches, ignores obsolete responses and opens the original subdirectory", async () => {
	await click("h3 button");
	await search("d:/DEV");
	expect(container.textContent).toContain("子目录");
	await search("");
	expect(button("h3 button").getAttribute("aria-expanded")).toBe("false");
	const stale = deferred<SearchHit[]>();
	vi.mocked(searchSessions)
		.mockReturnValueOnce(stale.promise)
		.mockResolvedValueOnce([hit, { ...hit, entryId: "m2", excerpt: "第二条" }]);
	await search("过期");
	await search("匹配");
	await act(async () => stale.resolve([{ ...hit, sessionId: "副本" }]));
	expect(container.querySelectorAll(".session-row")).toHaveLength(1);
	expect(container.textContent).toContain("匹配内容");
	expect(container.textContent).toContain("第二条");
	await click(".session-row");
	expect(open).toHaveBeenCalledWith(
		{ sessionId: "子目录", cwd: "D:\\Dev\\Demo\\src", title: "子目录" },
		"test",
	);
});

it("keeps local matches when transcript search fails and retries the current query", async () => {
	vi.mocked(searchSessions).mockRejectedValueOnce(new Error("unavailable"));
	await search("副本");
	expect(container.textContent).toContain("副本");
	expect(container.querySelector('[role="alert"]')?.textContent).toContain("搜索失败");
	await click('[role="alert"] button');
	await act(async () => vi.advanceTimersByTimeAsync(200));
	expect(searchSessions).toHaveBeenCalledTimes(2);
	expect(container.querySelector('[role="alert"]')).toBeNull();
	await search("无结果");
	expect(container.textContent).toContain("没有找到对话");
});

it("shows an unsaved background task and routes stop and retry to just that session", async () => {
	const stopSession = vi.fn(async () => true);
	const focusSession = vi.fn();
	const task = {
		id: "background",
		title: "编译",
		label: "运行中",
		working: true,
		closing: false,
		error: null,
	};
	await act(async () =>
		useConversationStore.setState({ stopSession, focusSession, sessions: [task] }),
	);
	expect(container.textContent).toContain("已打开 1 / 6");
	await click('button[title="编译"]');
	expect(focusSession).toHaveBeenCalledWith("background");
	await click('[aria-label="停止并关闭「编译」"]');
	expect(stopSession).toHaveBeenCalledWith("background");
	await act(async () =>
		useConversationStore.setState({ sessions: [{ ...task, closing: true, label: "停止中" }] }),
	);
	expect(button('[aria-label="停止并关闭「编译」"]').disabled).toBe(true);
	await act(async () =>
		useConversationStore.setState({
			sessions: [{ ...task, label: "停止失败", error: "停止超时" }],
		}),
	);
	expect(container.querySelector('[role="alert"]')?.textContent).toContain("停止超时");
	await click('[aria-label="重试停止「编译」"]');
	expect(stopSession).toHaveBeenCalledTimes(2);
	expect(stopSession).toHaveBeenLastCalledWith("background");
});
