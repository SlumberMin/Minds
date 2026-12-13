import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { parseReliabilitySummary, parseTraceDetail } from "../../../bridge/trace";
import fixture from "../model/trace-ipc.fixture.json";
import { ReliabilityReport } from "./reliability-view";
import { TurnUsageLine } from "./trace-detail";

function renderSummary(patch: Record<string, unknown> = {}) {
	const summary = parseReliabilitySummary({ ...fixture.summary, ...patch });
	const container = document.createElement("div");
	container.innerHTML = renderToStaticMarkup(<ReliabilityReport summary={summary} />);
	return container;
}

describe("observed usage and terminal statuses", () => {
	it("distinguishes completion, cancellation, failure and unreported turns", () => {
		const report = renderSummary();
		const values = Array.from(
			report.querySelectorAll(".reliability-tile"),
			(tile) => tile.textContent,
		);
		expect(values).toEqual([
			"全部回合3",
			"已完成1",
			"已取消1",
			"失败1",
			"Span 错误率33%1 / 3",
			"已知总量165",
			"输入100",
			"输出20",
			"缓存读取45",
			"缓存写入0",
		]);
		expect(report.textContent).toContain("已统计 1 个回合，另有 2 个回合用量未知");
		const { usage } = parseTraceDetail(fixture.detail);
		const line = renderToStaticMarkup(<TurnUsageLine usage={usage} />);
		expect(line).toContain("本轮用量 165 Token · 输入 100 · 输出 20 · 缓存读取 45 · 缓存写入 0");
	});

	it("shows unknown instead of zero, an inferred total or a cache hit rate", () => {
		const report = renderSummary({
			tracesWithUsage: 0,
			inputTokens: null,
			outputTokens: null,
			cacheReadTokens: null,
			cacheWriteTokens: null,
			totalTokens: null,
		});
		expect(report.textContent).toContain("所有回合的用量均未知");
		expect(report.textContent).toContain("缓存读取未知");
		expect(report.textContent).not.toContain("命中");
		expect(renderToStaticMarkup(<TurnUsageLine usage={null} />)).toContain("本轮用量未知");
		expect(renderSummary({ totalTokens: null }).textContent).toContain("已知总量未知");
	});
});
