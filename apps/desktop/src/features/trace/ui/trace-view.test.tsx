import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { listTraces, loadTrace, parseTraceDetail, parseTraceList } from "../../../bridge/trace";
import fixture from "../model/trace-ipc.fixture.json";
import { useTraceStore } from "../model/trace-store";
import { TraceView } from "./trace-view";

vi.mock("../../../bridge/trace", async (original) => ({
	...(await original<typeof import("../../../bridge/trace")>()),
	listTraces: vi.fn(),
	loadTrace: vi.fn(),
}));

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

it("opens the newest turn, hides raw payloads, and retains failures even with zero duration", async () => {
	const trace = { ...fixture.detail.trace, title: "turn-27", finishedAt: 1000 };
	const other = { ...trace, id: "other", title: "另一轮对话", status: "cancelled" };
	const span = {
		...fixture.detail.spans[0],
		name: "tool:read",
		status: "error",
		finishedAt: 1000,
		kind: { kind: "tool", toolName: "read", isError: true },
		error: { kind: "tool-error", category: "permission-denied", message: "restricted" },
		input: { source: "inline", value: { path: "a.txt", extra: "hidden-field" } },
	};
	vi.mocked(listTraces).mockResolvedValue(
		parseTraceList([
			{ ...trace, spanCount: 1 },
			{ ...other, spanCount: 0 },
		]),
	);
	vi.mocked(loadTrace)
		.mockResolvedValueOnce(parseTraceDetail({ trace, spans: [span] }))
		.mockResolvedValueOnce(parseTraceDetail({ trace: other, spans: [] }));
	const container = document.createElement("div");
	const root = createRoot(container);
	try {
		await act(async () => root.render(<TraceView />));
		expect(container.textContent).toContain("使用工具 1 次，其中 1 次失败");
		expect(container.textContent).toContain("读取文件");
		expect(container.textContent).toContain("没有获得权限");
		expect(container.textContent).toContain("a.txt");
		expect(container.textContent).not.toContain("hidden-field");
		expect(container.querySelector("aside")?.textContent).not.toContain("turn-27");
		await act(async () =>
			container.querySelector<HTMLButtonElement>("button[aria-expanded]")?.click(),
		);
		expect(container.textContent).toContain("hidden-field");
		expect(container.textContent).toContain("restricted");
		const filter = container.querySelector("select");
		if (!filter) throw new Error("missing filter");
		await act(async () => {
			filter.value = "cancelled";
			filter.dispatchEvent(new Event("change", { bubbles: true }));
		});
		expect(loadTrace).toHaveBeenLastCalledWith("other");
		expect(container.textContent).toContain("没有记录具体步骤");
		expect(container.textContent).not.toContain("hidden-field");
	} finally {
		await act(async () => root.unmount());
		useTraceStore.setState(useTraceStore.getInitialState(), true);
	}
});
