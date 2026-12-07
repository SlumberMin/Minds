import type { UsageTotals } from "../model/conversation-state";

interface UsagePanelProps {
	usage: UsageTotals;
}

/** Format a token count compactly; exact values are in the tooltip. */
export function formatTokens(tokens: number): string {
	if (tokens >= 1_000_000) return `${(tokens / 1_000_000).toFixed(1)}M`;
	if (tokens >= 1_000) return `${(tokens / 1_000).toFixed(1)}k`;
	return String(tokens);
}

/** Format a cost. Small amounts keep more precision, or they read as zero. */
export function formatCost(cost: number): string {
	if (cost === 0) return "$0";
	if (cost < 0.01) return `$${cost.toFixed(4)}`;
	if (cost < 1) return `$${cost.toFixed(3)}`;
	return `$${cost.toFixed(2)}`;
}

/**
 * Token and cost totals for the session.
 *
 * Cache reads are shown next to plain input on purpose: a cache miss is often
 * the dominant cost, and a single "input" number hides that. An empty session
 * states that no usage has been reported rather than showing a table of zeros.
 */
export function UsagePanel({ usage }: UsagePanelProps) {
	if (usage.turns === 0) {
		return (
			<section className="glass-float rounded-xl border border-border p-3">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">用量</h2>
				<p className="mt-1.5 text-2xs text-muted-foreground">
					还没有完成的回合。Runtime 报告用量后会显示在这里。
				</p>
			</section>
		);
	}

	// Share of prompt tokens that were served from cache.
	const promptTokens = usage.inputTokens + usage.cacheReadTokens + usage.cacheWriteTokens;
	const cacheShare = promptTokens > 0 ? usage.cacheReadTokens / promptTokens : 0;

	return (
		<section className="glass-float rounded-xl border border-border p-3">
			<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">用量</h2>
			<dl className="mt-2 space-y-1 text-2xs">
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground">回合</dt>
					<dd className="font-mono">{usage.turns}</dd>
				</div>
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground">输入</dt>
					<dd className="font-mono" title={`${usage.inputTokens} tokens`}>
						{formatTokens(usage.inputTokens)}
					</dd>
				</div>
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground">输出</dt>
					<dd className="font-mono" title={`${usage.outputTokens} tokens`}>
						{formatTokens(usage.outputTokens)}
					</dd>
				</div>
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground" title="命中缓存的输入 token；越高越省">
						缓存命中
					</dt>
					<dd
						className="font-mono"
						title={`${usage.cacheReadTokens} tokens（占提示词 ${Math.round(cacheShare * 100)}%）`}
					>
						{formatTokens(usage.cacheReadTokens)}
					</dd>
				</div>
				{usage.cacheWriteTokens > 0 && (
					<div className="flex items-baseline justify-between gap-2">
						<dt className="text-muted-foreground">缓存写入</dt>
						<dd className="font-mono">{formatTokens(usage.cacheWriteTokens)}</dd>
					</div>
				)}
				<div className="flex items-baseline justify-between gap-2 border-t border-border pt-1">
					<dt className="text-muted-foreground">合计</dt>
					<dd className="font-mono">{formatCost(usage.cost)}</dd>
				</div>
			</dl>
		</section>
	);
}
