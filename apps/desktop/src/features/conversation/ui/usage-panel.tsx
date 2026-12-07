import { type CSSProperties, useCallback, useEffect, useState } from "react";
import { isTauriHost } from "../../../bridge";
import { type SessionStatsDto, sessionStats } from "../../../bridge/runtime-query";
import type { UsageTotals } from "../model/conversation-state";
import { compositionOf, trendOf, type UsageKind } from "../model/usage-model";

interface UsagePanelProps {
	usage: UsageTotals;
	/** Open session id, when one exists; enables the runtime's authoritative stats. */
	sessionId?: string;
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
 * ADR-0007 keeps this palette monochrome. Series are told apart by lightness
 * and fill pattern (hatch / dots), so they stay readable in greyscale and for
 * colour-blind users. `--chart-*` is left alone: those are shadcn slots.
 */
const SERIES: Record<UsageKind, CSSProperties> = {
	input: {
		backgroundColor: "color-mix(in oklch, var(--foreground) 22%, transparent)",
	},
	cacheRead: {
		backgroundColor: "var(--secondary)",
		backgroundImage:
			"repeating-linear-gradient(45deg, var(--muted-foreground) 0 1px, transparent 1px 4px)",
	},
	cacheWrite: {
		backgroundColor: "var(--secondary)",
		backgroundImage: "radial-gradient(var(--muted-foreground) 1px, transparent 1px)",
		backgroundSize: "4px 4px",
	},
	output: {
		backgroundColor: "color-mix(in oklch, var(--foreground) 78%, transparent)",
	},
};

/** Cap the sparkline so an old session does not render hundreds of hairlines. */
const TREND_LIMIT = 24;

/**
 * Token and cost totals for the session.
 *
 * Cache reads are shown next to plain input on purpose: a cache miss is often
 * the dominant cost, and a single "input" number hides that. The stacked bar
 * gives the same split at a glance; the sparkline shows whether a later turn
 * started costing more. An empty session states that no usage has been
 * reported rather than showing a table of zeros.
 */
export function UsagePanel({ usage, sessionId }: UsagePanelProps) {
	const runtimeStats = isTauriHost && sessionId ? <RuntimeStats sessionId={sessionId} /> : null;

	if (usage.turns === 0) {
		return (
			<section className="glass-float rounded-xl border border-border p-3">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">用量</h2>
				<p className="mt-1.5 text-2xs text-muted-foreground">
					还没有完成的对话回合。AI 引擎报告用量后会显示在这里。
				</p>
				{runtimeStats}
			</section>
		);
	}

	const segments = compositionOf(usage);
	const points = trendOf(usage);
	// Share of prompt tokens that were served from cache.
	const promptTokens = usage.inputTokens + usage.cacheReadTokens + usage.cacheWriteTokens;
	const cacheShare = promptTokens > 0 ? usage.cacheReadTokens / promptTokens : 0;

	return (
		<section className="glass-float rounded-xl border border-border p-3">
			<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">用量</h2>

			<div className="mt-2" role="img" aria-label="本对话用量构成">
				<div className="flex h-2 w-full overflow-hidden rounded-full border border-border">
					{segments
						.filter((segment) => segment.share > 0)
						.map((segment) => (
							<div
								key={segment.kind}
								className="h-full"
								style={{ ...SERIES[segment.kind], width: `${segment.share * 100}%` }}
								title={`${segment.label}：${formatTokens(segment.tokens)}（${Math.round(segment.share * 100)}%）`}
							/>
						))}
				</div>
				<div className="mt-1.5 flex flex-wrap gap-x-3 gap-y-0.5">
					{segments.map((segment) => (
						<span
							key={segment.kind}
							className="flex items-center gap-1 text-2xs text-muted-foreground"
						>
							<span
								className="inline-block h-2 w-2 shrink-0 rounded-[2px] border border-border"
								style={SERIES[segment.kind]}
							/>
							{segment.label} {Math.round(segment.share * 100)}%
						</span>
					))}
				</div>
			</div>

			{points.length > 1 && <TrendStrip points={points} />}

			<dl className="mt-2 space-y-1 text-2xs">
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground">回合</dt>
					<dd className="font-mono">{usage.turns}</dd>
				</div>
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground">输入</dt>
					<dd className="font-mono" title={`${formatTokens(usage.inputTokens)}`}>
						{formatTokens(usage.inputTokens)}
					</dd>
				</div>
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground">输出</dt>
					<dd className="font-mono" title={`${formatTokens(usage.outputTokens)}`}>
						{formatTokens(usage.outputTokens)}
					</dd>
				</div>
				<div className="flex items-baseline justify-between gap-2">
					<dt className="text-muted-foreground" title="从缓存读取的部分；越高越省">
						缓存命中
					</dt>
					<dd
						className="font-mono"
						title={`${formatTokens(usage.cacheReadTokens)}（占提示词 ${Math.round(cacheShare * 100)}%）`}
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
			{runtimeStats}
		</section>
	);
}

/**
 * The runtime's own account of the session, fetched on demand.
 *
 * The turn-by-turn accumulation above only knows what the runtime reported
 * mid-flight; this is what the session file itself backs, including the
 * context-window pressure nothing else in the UI shows. A failed query stays
 * quiet — the accumulated numbers remain correct for what they cover.
 */
function RuntimeStats({ sessionId }: { sessionId: string }) {
	const [stats, setStats] = useState<SessionStatsDto | null>(null);
	const [failed, setFailed] = useState(false);

	const load = useCallback(async () => {
		try {
			setStats(await sessionStats(sessionId));
			setFailed(false);
		} catch {
			setFailed(true);
		}
	}, [sessionId]);

	useEffect(() => {
		setStats(null);
		setFailed(false);
		void load();
	}, [load]);

	const context = stats?.context ?? null;
	const percent = context ? Math.min(100, Math.max(0, context.percent)) : 0;

	return (
		<div className="mt-2 border-t border-border pt-1.5" data-runtime-stats="">
			<div className="mb-1 flex items-baseline justify-between gap-2">
				<span className="text-2xs text-muted-foreground">AI 引擎统计</span>
				<button
					type="button"
					onClick={() => void load()}
					className="rounded-md border border-border px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent"
				>
					刷新
				</button>
			</div>
			{failed && <p className="text-2xs text-muted-foreground">AI 引擎统计暂不可用。</p>}
			{stats && (
				<dl className="space-y-1 text-2xs">
					<div className="flex items-baseline justify-between gap-2">
						<dt className="text-muted-foreground">消息</dt>
						<dd
							className="font-mono"
							title={`用户 ${stats.userMessages} / 助手 ${stats.assistantMessages} / 工具调用 ${stats.toolCalls}`}
						>
							{stats.totalMessages}
						</dd>
					</div>
					<div className="flex items-baseline justify-between gap-2">
						<dt className="text-muted-foreground">累计成本</dt>
						<dd className="font-mono">{formatCost(stats.cost)}</dd>
					</div>
					{context && (
						<div className="flex items-baseline justify-between gap-2">
							<dt
								className="text-muted-foreground"
								title={`已用 ${formatTokens(context.tokens)} / 窗口 ${formatTokens(context.contextWindow)}`}
							>
								上下文占用
							</dt>
							<dd className="font-mono">{Math.round(context.percent)}%</dd>
						</div>
					)}
				</dl>
			)}
			{context && (
				<div
					className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full border border-border"
					role="img"
					aria-label={`上下文窗口占用 ${Math.round(percent)}%`}
				>
					<div
						className="h-full bg-muted-foreground/60"
						style={{ width: `${percent}%` }}
						title={`已用 ${formatTokens(context.tokens)} / 窗口 ${formatTokens(context.contextWindow)}`}
					/>
				</div>
			)}
		</div>
	);
}

function TrendStrip({ points }: { points: ReturnType<typeof trendOf> }) {
	const visible = points.slice(-TREND_LIMIT);
	const max = Math.max(...visible.map((point) => point.totalTokens), 1);
	return (
		<div className="mt-2 border-t border-border pt-1.5">
			<div className="mb-1 flex items-baseline justify-between">
				<span className="text-2xs text-muted-foreground">每回合 token</span>
				<span className="text-2xs text-muted-foreground">最近 {visible.length} 回合</span>
			</div>
			<div
				className="flex h-8 items-end gap-0.5"
				role="img"
				aria-label={`最近 ${visible.length} 回合 token 趋势`}
			>
				{visible.map((point) => (
					<div
						key={point.turn}
						className="min-w-0 flex-1 rounded-t-[2px]"
						style={{
							...SERIES.output,
							height: `${Math.max(3, (point.totalTokens / max) * 100)}%`,
						}}
						title={`第 ${point.turn} 回合：${point.totalTokens} tokens，${formatCost(point.cost)}`}
					/>
				))}
			</div>
		</div>
	);
}
