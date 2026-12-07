import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { UsageTotals } from "../model/conversation-state";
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

describe("UsagePanel rendering", () => {
	it("states the empty case instead of showing a table of zeros", () => {
		const html = renderToStaticMarkup(<UsagePanel usage={usage()} />);
		expect(html).toContain("还没有完成的回合");
		expect(html).not.toContain("本会话 token 构成");
	});

	it("renders the monochrome composition bar, legend and trend", () => {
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
					history: [
						{
							inputTokens: 50,
							outputTokens: 30,
							cacheReadTokens: 100,
							cacheWriteTokens: 0,
							totalTokens: 180,
							cost: 0.01,
						},
						{
							inputTokens: 50,
							outputTokens: 30,
							cacheReadTokens: 200,
							cacheWriteTokens: 40,
							totalTokens: 320,
							cost: 0.02,
						},
					],
				})}
			/>,
		);

		expect(html).toContain("本会话 token 构成");
		expect(html).toContain("缓存命中");
		expect(html).toContain("最近 2 回合 token 趋势");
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
					history: [
						{
							inputTokens: 10,
							outputTokens: 5,
							cacheReadTokens: 0,
							cacheWriteTokens: 0,
							totalTokens: 15,
							cost: 0.001,
						},
					],
				})}
			/>,
		);
		expect(html).toContain("本会话 token 构成");
		expect(html).not.toContain("最近 1 回合 token 趋势");
	});
});
