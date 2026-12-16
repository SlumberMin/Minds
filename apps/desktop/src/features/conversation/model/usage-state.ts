/**
 * Usage accounting for one conversation.
 *
 * Kept apart from the reducer because it is a value of its own: the usage panel,
 * the composer indicator and the turn headers all read these totals, and none of
 * them should have to know how a runtime event became a number.
 */
import type { UsageReport } from "@minds/runtime-contract";

/** One finished turn's usage, kept for the usage trend chart. */
export interface TurnUsage {
	inputTokens: number;
	outputTokens: number;
	cacheReadTokens: number | null;
	cacheWriteTokens: number;
	totalTokens: number;
	cost: number;
}

export function turnUsageOf(report: UsageReport): TurnUsage {
	return {
		inputTokens: report.inputTokens,
		outputTokens: report.outputTokens,
		cacheReadTokens: report.cacheReadTokens,
		cacheWriteTokens: report.cacheWriteTokens,
		totalTokens: report.totalTokens,
		cost: report.cost.total,
	};
}

/** Session totals, kept separate from any single turn's report. */
export interface UsageTotals {
	/** Report count for the usage panel. A disk aggregate counts once when no turn detail exists. */
	turns: number;
	inputTokens: number;
	outputTokens: number;
	cacheReadTokens: number | null;
	cacheWriteTokens: number;
	totalTokens: number;
	cost: number;
	/** One entry per finished turn, in arrival order. */
	history: TurnUsage[];
}

export const NO_USAGE: UsageTotals = {
	turns: 0,
	inputTokens: 0,
	outputTokens: 0,
	cacheReadTokens: 0,
	cacheWriteTokens: 0,
	totalTokens: 0,
	cost: 0,
	history: [],
};

/** Add one turn's report to the running totals. */
export function addUsage(totals: UsageTotals, report: UsageReport): UsageTotals {
	return {
		turns: totals.turns + 1,
		inputTokens: totals.inputTokens + report.inputTokens,
		outputTokens: totals.outputTokens + report.outputTokens,
		cacheReadTokens:
			totals.cacheReadTokens === null || report.cacheReadTokens === null
				? null
				: totals.cacheReadTokens + report.cacheReadTokens,
		cacheWriteTokens: totals.cacheWriteTokens + report.cacheWriteTokens,
		totalTokens: totals.totalTokens + report.totalTokens,
		cost: totals.cost + report.cost.total,
		history: [...totals.history, turnUsageOf(report)],
	};
}
