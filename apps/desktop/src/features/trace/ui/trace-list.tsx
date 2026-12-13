/**
 * Trace list sidebar: shows recent traces grouped by session.
 *
 * Each row shows the trace title (or id), duration, status badge, and span
 * count. Selecting a row loads the full trace detail in the main panel.
 */
import { Activity } from "lucide-react";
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

const SKELETON_ROWS = ["a", "b", "c", "d", "e"] as const;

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
		<li>
			<button
				type="button"
				aria-current={selected ? "true" : undefined}
				title={trace.title ?? trace.id}
				className={`trace-row ${selected ? "trace-row--selected" : ""}`}
				onClick={onSelect}
			>
				<span className="trace-row__title">{trace.title ?? trace.id.slice(0, 12)}</span>
				<span className="trace-row__meta">
					<span className={`trace-status trace-status--${trace.status}`}>
						{statusLabel(trace.status)}
					</span>
					<span className="trace-row__duration">
						{formatDuration(trace.startedAt, trace.finishedAt)}
					</span>
					<span className="trace-row__spans">{trace.spanCount} spans</span>
				</span>
			</button>
		</li>
	);
}

export function TraceList() {
	const { traces, selectedTraceId, loading, refresh, selectTrace, error } = useTraceStore();

	useEffect(() => {
		void refresh();
	}, [refresh]);

	if (loading && traces.length === 0) {
		return (
			<div className="trace-list" role="status" aria-busy="true" aria-label="正在加载 trace">
				{SKELETON_ROWS.map((id) => (
					<div key={id} className="trace-skeleton">
						<span className="trace-skeleton__bar" style={{ width: "70%" }} />
						<span className="trace-skeleton__bar" style={{ width: "45%" }} />
					</div>
				))}
			</div>
		);
	}

	if (error) {
		return (
			<div className="trace-list__empty" role="alert">
				<span>读取追踪列表失败，{error}</span>
				<button type="button" className="trace-retry" onClick={() => void refresh()}>
					重试
				</button>
			</div>
		);
	}

	if (traces.length === 0) {
		return (
			<div className="trace-list__empty minds-enter">
				<span className="trace-empty__icon" aria-hidden="true">
					<Activity size={18} strokeWidth={1.5} />
				</span>
				<span className="trace-list__empty-title">暂无 trace 记录</span>
				<span>运行一次会话后，这里会列出它的调用链。</span>
			</div>
		);
	}

	return (
		<ul className="trace-list" aria-label="Trace 列表">
			{traces.map((trace) => (
				<TraceRow
					key={trace.id}
					trace={trace}
					selected={trace.id === selectedTraceId}
					onSelect={() => void selectTrace(trace.id)}
				/>
			))}
		</ul>
	);
}
