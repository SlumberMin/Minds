import { Button } from "@minds/ui";
import { History } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useSessionListStore } from "../../sessions/model/session-list-store";
import { duration, localTime, runTitle, STATUS } from "../model/trace-display";
import { TRACE_LIMIT, useTraceStore } from "../model/trace-store";
import { TraceDetail } from "./trace-detail";
import { ReadError, Reading } from "./trace-state";

export function TraceList() {
	const { traces, selectedTraceId, loading, refresh, selectTrace, error } = useTraceStore();
	const sessions = useSessionListStore((s) => s.sessions);
	const titles = useMemo(() => new Map(sessions.map((s) => [s.id, s.title])), [sessions]);
	const [filter, setFilter] = useState("");
	const filtered = filter ? traces.filter((t) => t.status === filter) : traces;
	const current = filtered.find((t) => t.id === selectedTraceId) ?? filtered[0];

	useEffect(() => {
		if (current && current.id !== selectedTraceId) void selectTrace(current.id);
	}, [current, selectedTraceId, selectTrace]);

	if (error !== null) {
		return <ReadError label="无法读取最近的运行记录" error={error} retry={() => void refresh()} />;
	}
	if (!traces.length) {
		if (loading) return <Reading label="正在读取运行记录…" />;
		return (
			<div className="trace-message">
				<History aria-hidden="true" size={20} strokeWidth={1.5} />
				<h2>还没有运行记录</h2>
				<p>在对话里发送一条消息，等这一轮结束后回来刷新。</p>
				<Button variant="primary" onClick={() => void refresh()}>
					检查新记录
				</Button>
			</div>
		);
	}

	return (
		<div className="trace-view__body">
			<aside className="trace-view__sidebar">
				<div className="flex flex-wrap items-center justify-between gap-2 px-4 py-3">
					<label className="text-xs text-muted-foreground flex items-center gap-1.5">
						状态
						<select value={filter} onChange={(e) => setFilter(e.currentTarget.value)}>
							<option value="">全部</option>
							{Object.entries(STATUS).map(([key, label]) => (
								<option key={key} value={key}>
									{label}
								</option>
							))}
						</select>
					</label>
					<span role="status" className="text-xs tabular-nums text-muted-foreground">
						{filter ? `${filtered.length} / ${traces.length} 条` : `最近 ${traces.length} 条`}
					</span>
				</div>
				<ul aria-label="最近的运行记录" className="trace-list">
					{filtered.map((trace) => {
						const title = runTitle(trace, titles);
						return (
							<li key={trace.id}>
								<button
									type="button"
									className="trace-row"
									title={title}
									aria-current={current?.id === trace.id ? "true" : undefined}
									onClick={() => {
										if (trace.id !== selectedTraceId) void selectTrace(trace.id);
									}}
								>
									<span className="flex items-center gap-2">
										<span className="flex-1 truncate font-medium">{title}</span>
										<span className="trace-status" data-state={trace.status}>
											{STATUS[trace.status]}
										</span>
									</span>
									<span className="flex flex-wrap justify-between gap-x-2 text-muted-foreground text-2xs tabular-nums">
										<span>{localTime(trace.startedAt)}</span>
										{trace.finishedAt !== null && (
											<span>{duration(trace.startedAt, trace.finishedAt)}</span>
										)}
									</span>
								</button>
							</li>
						);
					})}
				</ul>
				{traces.length === TRACE_LIMIT && (
					<p className="px-4 py-2 text-2xs text-muted-foreground">
						仅显示最近 {TRACE_LIMIT} 条记录
					</p>
				)}
			</aside>
			{!current ? (
				<div className="trace-message">
					<h2>最近的记录中没有符合条件的对话</h2>
					<Button onClick={() => setFilter("")}>查看全部状态</Button>
				</div>
			) : current.id !== selectedTraceId ? (
				<Reading label="正在读取详情…" />
			) : (
				<TraceDetail key={current.id} title={runTitle(current, titles)} />
			)}
		</div>
	);
}
