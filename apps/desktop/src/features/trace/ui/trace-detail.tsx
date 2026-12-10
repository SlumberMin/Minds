/**
 * Trace detail: shows the spans of a selected trace as a simple timeline.
 *
 * Each span is rendered as a row with its name, kind badge, duration bar,
 * and status. Spans are indented by depth (computed from parent_id links).
 * The full detail view (B2 waterfall, B3 span panel) builds on this.
 */

import type { SpanData, SpanKind } from "../../../bridge/trace";
import { useTraceStore } from "../model/trace-store";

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

function computeDepth(spans: SpanData[]): Map<string, number> {
	const depth = new Map<string, number>();
	const byId = new Map(spans.map((span) => [span.id, span]));
	for (const span of spans) {
		let current: SpanData | undefined = span;
		let d = 0;
		while (current?.parentId != null && d < 20) {
			d += 1;
			current = byId.get(current.parentId);
		}
		depth.set(span.id, d);
	}
	return depth;
}

function SpanRow({ span, depth }: { span: SpanData; depth: number }) {
	return (
		<div className="span-row" style={{ paddingLeft: `${depth * 16 + 8}px` }}>
			<span className={`span-row__kind ${kindClass(span.kind)}`}>{kindLabel(span.kind)}</span>
			<span className="span-row__name">{span.name}</span>
			<span className="span-row__duration">
				{formatDurationUs(span.startedAt, span.finishedAt)}
			</span>
			<span className={`span-row__status span-row__status--${span.status}`}>{span.status}</span>
		</div>
	);
}

export function TraceDetail() {
	const { selectedTrace } = useTraceStore();

	if (selectedTrace === null) {
		return <div className="trace-detail__empty">选择一个 trace 查看详情</div>;
	}

	const { trace, spans } = selectedTrace;
	const depths = computeDepth(spans);

	return (
		<div className="trace-detail">
			<header className="trace-detail__header">
				<h3>{trace.title ?? trace.id}</h3>
				<span className={`trace-detail__status trace-detail__status--${trace.status}`}>
					{trace.status}
				</span>
				<span className="trace-detail__duration">
					{formatDurationUs(trace.startedAt, trace.finishedAt)}
				</span>
				<span className="trace-detail__count">{spans.length} spans</span>
			</header>
			<div className="trace-detail__spans">
				{spans.map((span: SpanData) => (
					<SpanRow key={span.id} span={span} depth={depths.get(span.id) ?? 0} />
				))}
			</div>
		</div>
	);
}
