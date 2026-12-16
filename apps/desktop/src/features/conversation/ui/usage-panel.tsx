import type { CSSProperties } from "react";
import type { SessionStatsDto } from "../../../bridge";
import { cacheRateOf, compositionOf, trendOf, type UsageKind } from "../model/usage-model";
import type { UsageTotals } from "../model/usage-state";

interface UsagePanelProps {
	usage: UsageTotals;
	/** The runtime's own account of the session, when one has been read. */
	stats?: SessionStatsDto | null;
	failed?: boolean;
	loading?: boolean;
	onRefresh?: (() => void) | null;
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
	output: {
		backgroundColor: "color-mix(in oklch, var(--foreground) 78%, transparent)",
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
};

/** Cap the sparkline so an old session does not render hundreds of hairlines. */
const TREND_LIMIT = 24;

/** Above this share of the window, the next turn is likely to lose context. */
const CONTEXT_PRESSURE = 80;

/** Long sessions resend the cached prefix every turn; warn on turn count
 * too, since the window share alone stays low while the cache does the work. */
const LONG_SESSION_TURNS = 100;

/**
 * Token and cost totals for the session.
 *
 * The three anchors are what a reader wants at a glance — how much this
 * conversation cost, in tokens, in money, and how close it is to the window
 * limit — so the numbers are the large element and their labels are footnotes.
 * Cache reads are shown next to plain input on purpose: a cache miss is often
 * the dominant cost, and a single "input" number hides that. An empty session
 * says so rather than showing a table of zeros.
 */
export function UsagePanel({
	usage,
	stats = null,
	failed = false,
	loading = false,
	onRefresh = null,
}: UsagePanelProps) {
	if (usage.turns === 0) {
		return (
			<section aria-label="用量" className="glass-card rounded-2xl p-3.5">
				<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">用量</h2>
				<p className="mt-1.5 text-2xs text-muted-foreground">完成第一轮对话后显示。</p>
			</section>
		);
	}

	const segments = compositionOf(usage);
	const cacheRate = cacheRateOf(usage);
	const points = trendOf(usage);
	const context = stats?.context ?? null;
	const contextPercent = context ? Math.min(100, Math.max(0, context.percent)) : 0;

	return (
		<section aria-label="用量" className="glass-card rounded-2xl p-3.5">
			<h2 className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">用量</h2>

			<dl className="mt-2 space-y-1">
				<Anchor
					label="本对话用量"
					value={formatTokens(usage.totalTokens)}
					title={`${usage.totalTokens} tokens`}
				/>
				<Anchor
					label="成本"
					value={formatCost(usage.cost)}
					// The contract carries no currency code, so the amount is shown as
					// reported and never converted.
					title="AI 引擎上报的成本，通常以美元计价"
				/>
				<Anchor
					label="缓存命中率"
					value={cacheRate === null ? "未知" : `${Math.round(cacheRate * 100)}%`}
					title={
						cacheRate === null
							? "尚无提示侧用量数据：缓存读取 /（输入 + 缓存读取 + 缓存写入）"
							: `缓存读取 ${formatTokens(usage.cacheReadTokens)} /（输入 ${formatTokens(usage.inputTokens)} + 缓存读取 + 缓存写入 ${formatTokens(usage.cacheWriteTokens)}）；缓存写入未上报时按 0 计算，命中率可能高估`
					}
				/>
				{context && (
					<Anchor
						label="上下文占用"
						value={`${Math.round(context.percent)}%`}
						title={`已用 ${formatTokens(context.tokens)} / 窗口 ${formatTokens(context.contextWindow)}`}
					/>
				)}
			</dl>

			{context && (
				<div
					className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full border border-border"
					role="img"
					aria-label={`上下文窗口占用 ${Math.round(contextPercent)}%`}
				>
					<div
						className="h-full rounded-full bg-primary"
						style={{ width: `${contextPercent}%` }}
						title={`已用 ${formatTokens(context.tokens)} / 窗口 ${formatTokens(context.contextWindow)}`}
					/>
				</div>
			)}
			{context && context.percent >= CONTEXT_PRESSURE && (
				<p className="mt-1.5 text-2xs text-foreground">
					上下文接近上限，建议开新对话或压缩上下文。
				</p>
			)}
			{usage.turns >= LONG_SESSION_TURNS && (
				<p className="mt-1.5 text-2xs text-muted-foreground">
					已累积 {usage.turns} 轮：每轮都会重发缓存上下文，阶段任务告一段落后可考虑新开对话。
				</p>
			)}

			<div className="mt-2.5" role="img" aria-label="本对话用量构成">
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
				<dl className="mt-1.5 grid grid-cols-2 gap-x-3 gap-y-1 text-2xs">
					{segments.map((segment) => (
						<div key={segment.kind} className="flex items-center gap-1.5">
							<dt className="flex min-w-0 flex-1 items-center gap-1.5 text-muted-foreground">
								<span
									className="inline-block h-2 w-2 shrink-0 rounded-[2px] border border-border"
									style={SERIES[segment.kind]}
								/>
								<span className="truncate">{segment.label}</span>
							</dt>
							<dd
								className="font-mono tabular-nums"
								title={`${segment.tokens} tokens（${Math.round(segment.share * 100)}%）`}
							>
								{formatTokens(segment.tokens)}
							</dd>
						</div>
					))}
				</dl>
			</div>

			{points.length > 1 && <TrendStrip points={points} />}

			<RuntimeAccount stats={stats} failed={failed} loading={loading} onRefresh={onRefresh} />
		</section>
	);
}

/** One headline figure: the number is the anchor, the label is its footnote. */
function Anchor({ label, value, title }: { label: string; value: string; title: string }) {
	return (
		<div className="flex items-baseline justify-between gap-2">
			<dt className="glass-label">{label}</dt>
			<dd className="glass-stat" title={title}>
				{value}
			</dd>
		</div>
	);
}

/**
 * What the runtime's own account adds beyond the turn-by-turn totals.
 *
 * A failed query stays quiet — the accumulated numbers remain correct for what
 * they cover, and a panel that reports "unavailable" for a query nobody asked
 * for is noise.
 */
function RuntimeAccount({
	stats,
	failed,
	loading,
	onRefresh,
}: {
	stats: SessionStatsDto | null;
	failed: boolean;
	loading: boolean;
	onRefresh: (() => void) | null;
}) {
	if (!stats && !failed && !loading) return null;

	return (
		<div className="mt-2 border-t border-border pt-1.5" data-runtime-stats="">
			<div className="mb-1 flex items-baseline justify-between gap-2">
				<span className="text-2xs text-muted-foreground">AI 引擎统计</span>
				{onRefresh && (
					<button
						type="button"
						onClick={onRefresh}
						className="minds-pressable rounded-md border border-border px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent"
					>
						刷新
					</button>
				)}
			</div>
			{failed && <p className="text-2xs text-muted-foreground">AI 引擎统计暂不可用。</p>}
			{!stats && loading && <p className="text-2xs text-muted-foreground">正在读取…</p>}
			{stats && (
				<dl className="space-y-1 text-2xs">
					<div className="flex items-baseline justify-between gap-2">
						<dt className="text-muted-foreground">消息</dt>
						<dd
							className="font-mono tabular-nums"
							title={`用户 ${stats.userMessages} / 助手 ${stats.assistantMessages} / 工具调用 ${stats.toolCalls}`}
						>
							{stats.totalMessages}
						</dd>
					</div>
					{stats.reasoningTokens > 0 && (
						<div className="flex items-baseline justify-between gap-2">
							<dt className="text-muted-foreground">推理 token</dt>
							<dd className="font-mono tabular-nums">{formatTokens(stats.reasoningTokens)}</dd>
						</div>
					)}
					{stats.premiumRequests > 0 && (
						<div className="flex items-baseline justify-between gap-2">
							<dt className="text-muted-foreground">高级请求</dt>
							<dd className="font-mono tabular-nums">{stats.premiumRequests}</dd>
						</div>
					)}
				</dl>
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
				<span className="text-2xs text-muted-foreground">最近 {visible.length} 回合趋势</span>
				<span className="text-2xs text-muted-foreground">每回合 token</span>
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
