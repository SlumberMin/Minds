import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { SessionStatsDto } from "../../../bridge";
import type { UsageTotals } from "../model/usage-state";
import { UsagePanel } from "./usage-panel";

const usage = (overrides: Partial<UsageTotals> = {}): UsageTotals => ({
	turns: 0,
	inputTokens: 0,
	outputTokens: 0,
	cacheReadTokens: 0,
	cacheWriteTokens: 0,
	totalTokens: 0,
	cost: 0,
	history: [],
	...overrides,
});

const turn = (totalTokens: number, cost: number) => ({
	inputTokens: totalTokens / 4,
	outputTokens: totalTokens / 4,
	cacheReadTokens: totalTokens / 4,
	cacheWriteTokens: totalTokens / 4,
	totalTokens,
	cost,
});

const stats = (percent: number): SessionStatsDto => ({
	sessionId: "s1",
	userMessages: 2,
	assistantMessages: 2,
	toolCalls: 3,
	toolResults: 3,
	totalMessages: 7,
	inputTokens: 100,
	outputTokens: 60,
	cacheReadTokens: 300,
	cacheWriteTokens: 40,
	totalTokens: 500,
	reasoningTokens: 0,
	premiumRequests: 0,
	cost: 0.03,
	context: { tokens: 120_000, contextWindow: 200_000, percent },
});

describe("UsagePanel rendering", () => {
	it("states the empty case instead of showing a table of zeros", () => {
		const html = renderToStaticMarkup(<UsagePanel usage={usage()} />);
		expect(html).toContain("完成第一轮对话后显示");
		expect(html).not.toContain("本对话用量构成");
	});

	it("renders the monochrome composition bar, grouped breakdown and trend", () => {
		const html = renderToStaticMarkup(
			<UsagePanel
				usage={usage({
					turns: 2,
					inputTokens: 100,
					outputTokens: 60,
					cacheReadTokens: 300,
					cacheWriteTokens: 40,
					totalTokens: 500,
					cost: 0.03,
					history: [turn(180, 0.01), turn(320, 0.02)],
				})}
			/>,
		);

		expect(html).toContain("本对话用量构成");
		// The proposal groups the four buckets; cache reads are not folded into input.
		expect(html).toContain("输入");
		expect(html).toContain("输出");
		expect(html).toContain("缓存读取");
		expect(html).toContain("缓存写入");
		expect(html).toContain("最近 2 回合趋势");
		// The four series are distinguished by fills/patterns, not by --chart-*.
		expect(html).toContain("repeating-linear-gradient");
		expect(html).toContain("radial-gradient");
		expect(html).not.toContain("--chart-");
		expect(html).toContain("color-mix");
	});

	it("hides the trend until there are two finished turns", () => {
		const html = renderToStaticMarkup(
			<UsagePanel
				usage={usage({
					turns: 1,
					inputTokens: 10,
					outputTokens: 5,
					totalTokens: 15,
					history: [turn(15, 0.001)],
				})}
			/>,
		);
		expect(html).toContain("本对话用量构成");
		expect(html).not.toContain("最近 1 回合趋势");
	});

	it("keeps the anchors as the largest thing on the panel", () => {
		const html = renderToStaticMarkup(
			<UsagePanel
				usage={usage({
					turns: 1,
					totalTokens: 1_200_000,
					cost: 0.84,
					history: [turn(1_200_000, 0.84)],
				})}
			/>,
		);
		expect(html).toContain("本对话用量");
		expect(html).toContain("1.2M");
		expect(html).toContain("成本");
		expect(html).toContain("$0.84");
		// The anchors use the large stat style (liquid-glass.md §7).
		expect(html).toContain("glass-stat");
	});

	it("warns about a full context window only when the runtime reported one", () => {
		const pressured = renderToStaticMarkup(
			<UsagePanel
				usage={usage({ turns: 1, totalTokens: 10, history: [turn(10, 0)] })}
				stats={stats(84)}
			/>,
		);
		expect(pressured).toContain("上下文占用");
		expect(pressured).toContain("84%");
		expect(pressured).toContain("建议开新对话或压缩上下文");

		const calm = renderToStaticMarkup(
			<UsagePanel
				usage={usage({ turns: 1, totalTokens: 10, history: [turn(10, 0)] })}
				stats={stats(20)}
			/>,
		);
		expect(calm).toContain("20%");
		expect(calm).not.toContain("建议开新对话或压缩上下文");
	});

	it("shows no context anchor when the runtime reported no window", () => {
		const html = renderToStaticMarkup(
			<UsagePanel
				usage={usage({ turns: 1, totalTokens: 10, history: [turn(10, 0)] })}
				stats={{ ...stats(84), context: null }}
			/>,
		);
		expect(html).not.toContain("上下文占用");
		expect(html).not.toContain("建议开新对话或压缩上下文");
	});

	it("says so quietly when the runtime's own account cannot be read", () => {
		const html = renderToStaticMarkup(
			<UsagePanel usage={usage({ turns: 1, totalTokens: 10, history: [turn(10, 0)] })} failed />,
		);
		expect(html).toContain("AI 引擎统计暂不可用");
	});
});
