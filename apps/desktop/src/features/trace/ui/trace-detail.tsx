/**
 * Trace detail with waterfall timeline: horizontal bars positioned by time,
 * nested by parent_id, colored by SpanKind. Clicking a span opens a detail panel.
 */

import { GanttChart } from "lucide-react";
import type { SpanData, SpanKind, TurnUsage } from "../../../bridge/trace";
import { useTraceStore } from "../model/trace-store";
import { SpanDetailPanel } from "./span-detail-panel";
import "./waterfall.css";

function kindLabel(kind: SpanKind): string {
	return kind.kind;
}

function kindClass(kind: SpanKind): string {
	return `span-kind--${kind.kind}`;
}

function formatDurationUs(startUs: number, endUs: number | null): string {
	if (endUs === null) return "进行中";
	const ms = (endUs - startUs) / 1000;
	if (ms < 1000) return `${ms.toFixed(0)}ms`;
	if (ms < 60_000) return `${(ms / 1000).toFixed(1)}s`;
	return `${(ms / 60_000).toFixed(1)}m`;
}

function formatTimeUs(us: number): string {
	const ms = us / 1000;
	if (ms < 1000) return `${ms.toFixed(0)}ms`;
	return `${(ms / 1000).toFixed(2)}s`;
}

interface SpanLayout {
	span: SpanData;
	depth: number;
	leftPct: number;
	widthPct: number;
}

function computeLayout(spans: SpanData[], traceStart: number, traceEnd: number): SpanLayout[] {
	const traceDuration = traceEnd - traceStart;
	if (traceDuration <= 0) return [];

	const byId = new Map(spans.map((span) => [span.id, span]));
	const depthCache = new Map<string, number>();

	const getDepth = (span: SpanData): number => {
		const cached = depthCache.get(span.id);
		if (cached !== undefined) return cached;
		let d = 0;
		let current: SpanData | undefined = span;
		while (current?.parentId != null && d < 20) {
			d += 1;
			current = byId.get(current.parentId);
		}
		depthCache.set(span.id, d);
		return d;
	};

	return spans.map((span) => {
		const end = span.finishedAt ?? traceEnd;
		const leftPct = ((span.startedAt - traceStart) / traceDuration) * 100;
		const widthPct = Math.max(0.5, ((end - span.startedAt) / traceDuration) * 100);
		return {
			span,
			depth: getDepth(span),
			leftPct,
			widthPct,
		};
	});
}

function TimeAxis({ traceStart, traceEnd }: { traceStart: number; traceEnd: number }) {
	const duration = traceEnd - traceStart;
	const ticks = 5;
	const tickLabels = Array.from({ length: ticks }, (_, i) => {
		const t = traceStart + (duration * i) / (ticks - 1);
		return formatTimeUs(t - traceStart);
	});

	return (
		<div className="waterfall__axis">
			{tickLabels.map((label, i) => {
				const left = `${(i / (ticks - 1)) * 100}%`;
				return (
					<span key={left} className="waterfall__axis-tick" style={{ left }}>
						{label}
					</span>
				);
			})}
		</div>
	);
}

function WaterfallRow({
	layout,
	selected,
	onClick,
}: {
	layout: SpanLayout;
	selected: boolean;
	onClick: () => void;
}) {
	const { span, depth, leftPct, widthPct } = layout;

	return (
		<button
			type="button"
			aria-pressed={selected}
			title={span.name}
			className={`waterfall__row ${selected ? "waterfall__row--selected" : ""}`}
			style={{ paddingLeft: `${depth * 16 + 8}px` }}
			onClick={onClick}
		>
			<div className="waterfall__row-label">
				<span className={`span-row__kind ${kindClass(span.kind)}`}>{kindLabel(span.kind)}</span>
				<span className="waterfall__row-name">{span.name}</span>
			</div>
			<div className="waterfall__row-bar">
				<div
					className={`waterfall__bar ${kindClass(span.kind)}${span.finishedAt === null ? " waterfall__bar--open" : ""}${span.status === "error" ? " waterfall__bar--error" : ""}`}
					style={{ left: `${leftPct}%`, width: `${widthPct}%` }}
				>
					<div className="waterfall__tooltip">
						<div>{span.name}</div>
						<div>{formatDurationUs(span.startedAt, span.finishedAt)}</div>
					</div>
				</div>
			</div>
			<div className="waterfall__row-duration">
				{formatDurationUs(span.startedAt, span.finishedAt)}
			</div>
		</button>
	);
}

export function TurnUsageLine({ usage }: { usage: TurnUsage | null }) {
	const show = (n: number | null) => (n === null ? "未知" : n.toLocaleString());
	return (
		<p className="trace-detail__usage">
			{usage === null ? (
				"本轮用量未知"
			) : (
				<>
					本轮用量 {show(usage.totalTokens)} Token · 输入 {show(usage.inputTokens)} · 输出{" "}
					{show(usage.outputTokens)} · 缓存读取 {show(usage.cacheReadTokens)} · 缓存写入{" "}
					{show(usage.cacheWriteTokens)}
				</>
			)}
		</p>
	);
}

export function TraceDetail() {
	const { selectedTrace, selectedSpanId, selectSpan, selectedTraceId, selectTrace, detailError } =
		useTraceStore();

	if (selectedTraceId && !selectedTrace) {
		return detailError ? (
			<div className="trace-detail__empty" role="alert">
				<span>读取追踪详情失败，{detailError}</span>
				<button
					type="button"
					className="trace-retry"
					onClick={() => void selectTrace(selectedTraceId)}
				>
					重试
				</button>
			</div>
		) : (
			<div className="trace-detail__empty" role="status" aria-busy="true">
				正在读取追踪详情…
			</div>
		);
	}

	if (selectedTrace === null) {
		return (
			<div className="trace-detail__empty minds-enter">
				<span className="trace-empty__icon" aria-hidden="true">
					<GanttChart size={18} strokeWidth={1.5} />
				</span>
				<span className="trace-list__empty-title">未选择 trace</span>
				<span>从左侧列表选择一条，查看它的时间线与每个 span。</span>
			</div>
		);
	}

	const { trace, spans } = selectedTrace;
	const traceEnd =
		trace.finishedAt ??
		spans.reduce((end, span) => Math.max(end, span.finishedAt ?? span.startedAt), trace.startedAt);
	const layouts = computeLayout(spans, trace.startedAt, traceEnd);
	const selectedSpan = selectedSpanId ? spans.find((s) => s.id === selectedSpanId) : null;

	return (
		<div className="trace-detail">
			<header className="trace-detail__header">
				<h3>{trace.title ?? trace.id}</h3>
				<span className={`trace-status trace-status--${trace.status}`}>{trace.status}</span>
				<span className="trace-detail__duration">
					{formatDurationUs(trace.startedAt, trace.finishedAt)}
				</span>
				<span className="trace-detail__count">{spans.length} spans</span>
			</header>
			<TurnUsageLine usage={selectedTrace.usage} />
			<div className="trace-detail__body">
				<div className="waterfall">
					<TimeAxis traceStart={trace.startedAt} traceEnd={traceEnd} />
					<div className="waterfall__rows">
						{layouts.map((layout) => (
							<WaterfallRow
								key={layout.span.id}
								layout={layout}
								selected={layout.span.id === selectedSpanId}
								onClick={() => selectSpan(layout.span.id)}
							/>
						))}
					</div>
				</div>
				{selectedSpan && (
					<aside className="trace-detail__panel">
						<SpanDetailPanel span={selectedSpan} />
					</aside>
				)}
			</div>
		</div>
	);
}
