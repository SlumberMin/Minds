/**
 * Trace list sidebar: shows recent traces grouped by session.
 *
 * Each row shows the trace title (or id), duration, status badge, and span
 * count. Selecting a row loads the full trace detail in the main panel.
 */
import { useEffect } from "react";
import type { TraceSummary } from "../../../bridge/trace";
import { useTraceStore } from "../model/trace-store";

function formatDuration(startUs: number, endUs: number | null): string {
	if (endUs === null) return "进行中";
	const ms = (endUs - startUs) / 1000;
	if (ms < 1000) return `${ms.toFixed(0)}ms`;
	if (ms < 60_000) return `${(ms / 1000).toFixed(1)}s`;
	return `${(ms / 60_000).toFixed(1)}m`;
}

function statusLabel(status: string): string {
	switch (status) {
		case "completed":
			return "完成";
		case "failed":
			return "失败";
		case "cancelled":
			return "已取消";
		case "running":
			return "运行中";
		default:
			return status;
	}
}

function TraceRow({
	trace,
	selected,
	onSelect,
}: {
	trace: TraceSummary;
	selected: boolean;
	onSelect: () => void;
}) {
	return (
		<button
			type="button"
			className={`trace-row ${selected ? "trace-row--selected" : ""}`}
			onClick={onSelect}
		>
			<span className="trace-row__title">{trace.title ?? trace.id.slice(0, 12)}</span>
			<span className="trace-row__meta">
				<span className={`trace-row__status trace-row__status--${trace.status}`}>
					{statusLabel(trace.status)}
				</span>
				<span className="trace-row__duration">
					{formatDuration(trace.startedAt, trace.finishedAt)}
				</span>
				<span className="trace-row__spans">{trace.spanCount} spans</span>
			</span>
		</button>
	);
}

export function TraceList() {
	const { traces, selectedTraceId, loading, refresh, selectTrace } = useTraceStore();

	useEffect(() => {
		void refresh();
	}, [refresh]);

	if (loading && traces.length === 0) {
		return <div className="trace-list__empty">加载中…</div>;
	}

	if (traces.length === 0) {
		return <div className="trace-list__empty">暂无 trace 记录</div>;
	}

	return (
		<div className="trace-list" role="listbox" aria-label="Trace 列表">
			{traces.map((trace) => (
				<TraceRow
					key={trace.id}
					trace={trace}
					selected={trace.id === selectedTraceId}
					onSelect={() => void selectTrace(trace.id)}
				/>
			))}
		</div>
	);
}
