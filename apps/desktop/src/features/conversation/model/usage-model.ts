/**
 * Pure view-model helpers for the usage chart.
 *
 * ADR-0007 keeps the palette monochrome, so series are separated by lightness
 * and fill pattern rather than hue. The segment order is stable: the legend,
 * the stacked bar and the numbers in the panel all use the same one.
 */
import type { UsageTotals } from "./usage-state";

export type UsageKind = "input" | "output" | "cacheRead" | "cacheWrite";

export interface UsageSegment {
	kind: UsageKind;
	label: string;
	tokens: number;
	/** Fraction of all four segments, 0 when nothing has been reported. */
	share: number;
}

export interface UsageTrendPoint {
	/** 1-based turn number, for the tooltip. */
	turn: number;
	totalTokens: number;
	cost: number;
}

const SEGMENTS: ReadonlyArray<{ kind: UsageKind; label: string; field: keyof UsageTotals }> = [
	{ kind: "input", label: "输入", field: "inputTokens" },
	{ kind: "output", label: "输出", field: "outputTokens" },
	{ kind: "cacheRead", label: "缓存读取", field: "cacheReadTokens" },
	{ kind: "cacheWrite", label: "缓存写入", field: "cacheWriteTokens" },
];

/**
 * Token composition across the four reported buckets.
 *
 * The denominator is the sum of the buckets, not `totalTokens`: OMP counts
 * `totalTokens` differently across versions, and a share that does not add up
 * to 1 would make the stacked bar misleading.
 */
export function compositionOf(usage: UsageTotals): UsageSegment[] {
	const sum = SEGMENTS.reduce((total, segment) => total + number(usage[segment.field]), 0);
	return SEGMENTS.map((segment) => {
		const tokens = number(usage[segment.field]);
		return {
			kind: segment.kind,
			label: segment.label,
			tokens,
			share: sum > 0 ? tokens / sum : 0,
		};
	});
}

/**
 * Prompt-side cache hit rate: cacheRead / (input + cacheRead + cacheWrite).
 * Output stays out of the denominator — it is not prompt. Returns null
 * when nothing was reported, so callers say “未知” instead of a false 0%.
 * Providers that never emit cacheWrite report 0 for it, which inflates
 * the rate; the UI labels that rather than hiding it.
 */
export function cacheRateOf(usage: {
	inputTokens: number | null;
	cacheReadTokens: number | null;
	cacheWriteTokens: number | null;
}): number | null {
	if (usage.cacheReadTokens === null || usage.inputTokens === null) return null;
	const input = number(usage.inputTokens);
	const cacheRead = number(usage.cacheReadTokens);
	const cacheWrite = number(usage.cacheWriteTokens);
	const denominator = input + cacheRead + cacheWrite;
	return denominator > 0 ? cacheRead / denominator : null;
}

/** Per-turn totals in arrival order, for the sparkline. */
export function trendOf(usage: UsageTotals): UsageTrendPoint[] {
	return usage.history.map((turn, index) => ({
		turn: index + 1,
		totalTokens: number(turn.totalTokens),
		cost: number(turn.cost),
	}));
}

/** Never let a malformed runtime report produce NaN geometry. */
function number(value: unknown): number {
	return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;
}
