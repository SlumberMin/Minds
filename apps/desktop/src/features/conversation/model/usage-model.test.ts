import { describe, expect, it } from "vitest";
import { cacheRateOf, compositionOf, trendOf } from "./usage-model";
import type { UsageTotals } from "./usage-state";

const totals = (overrides: Partial<UsageTotals> = {}): UsageTotals => ({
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

describe("compositionOf", () => {
	it("shares add up to one and keep a stable order", () => {
		const segments = compositionOf(
			totals({
				inputTokens: 100,
				cacheReadTokens: 300,
				cacheWriteTokens: 40,
				outputTokens: 60,
			}),
		);
		expect(segments.map((segment) => segment.kind)).toEqual([
			"input",
			"output",
			"cacheRead",
			"cacheWrite",
		]);
		expect(segments.map((segment) => segment.share)).toEqual([
			100 / 500,
			60 / 500,
			300 / 500,
			40 / 500,
		]);
		expect(segments.reduce((sum, segment) => sum + segment.share, 0)).toBeCloseTo(1);
	});

	it("returns zero shares instead of NaN for an empty session", () => {
		const segments = compositionOf(totals());
		expect(segments).toHaveLength(4);
		expect(segments.every((segment) => segment.share === 0)).toBe(true);
	});

	it("ignores negative and non-finite values from a bad report", () => {
		const segments = compositionOf(
			totals({ inputTokens: Number.NaN, outputTokens: -5, cacheReadTokens: 10 }),
		);
		expect(segments[0]?.share).toBe(0);
		expect(segments[1]?.share).toBe(0);
		expect(segments[2]?.share).toBe(1);
		expect(segments[3]?.share).toBe(0);
	});
});

describe("trendOf", () => {
	it("maps history to 1-based turns in arrival order", () => {
		const points = trendOf(
			totals({
				history: [
					{
						inputTokens: 10,
						outputTokens: 5,
						cacheReadTokens: 0,
						cacheWriteTokens: 0,
						totalTokens: 15,
						cost: 0.01,
					},
					{
						inputTokens: 20,
						outputTokens: 10,
						cacheReadTokens: 0,
						cacheWriteTokens: 0,
						totalTokens: 30,
						cost: 0.02,
					},
				],
			}),
		);
		expect(points).toEqual([
			{ turn: 1, totalTokens: 15, cost: 0.01 },
			{ turn: 2, totalTokens: 30, cost: 0.02 },
		]);
	});

	it("is empty when no turn has finished", () => {
		expect(trendOf(totals())).toEqual([]);
	});
});

describe("cacheRateOf", () => {
	it("distinguishes missing reads from measured zero", () => {
		expect(cacheRateOf(totals({ inputTokens: 10, cacheReadTokens: null }))).toBeNull();
		expect(cacheRateOf(totals({ inputTokens: 10, cacheReadTokens: 0 }))).toBe(0);
	});
	it("is the prompt-side share, output excluded", () => {
		const usage = totals({
			inputTokens: 100,
			outputTokens: 9999,
			cacheReadTokens: 300,
			cacheWriteTokens: 40,
		});
		expect(cacheRateOf(usage)).toBeCloseTo(300 / 440);
	});

	it("is null when nothing was reported", () => {
		expect(cacheRateOf(totals())).toBeNull();
	});

	it("ignores negative and non-finite values from a bad report", () => {
		expect(
			cacheRateOf(totals({ inputTokens: Number.NaN, cacheReadTokens: 10, cacheWriteTokens: -1 })),
		).toBe(1);
	});
});
