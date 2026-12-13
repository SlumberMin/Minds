import { toolCopy } from "../model/tool-display";
import { toolStats } from "../model/tool-stats";
import { useToolsStore } from "../model/tools-store";
import { STATUS_META } from "./execution-history";
import { EmptyState, formatMs, Page, PageHeader } from "./kit";

export function UsageAnalytics() {
	const { tools, executions } = useToolsStore();
	if (!executions.length)
		return (
			<EmptyState
				title="还没有使用记录"
				description="到「使用工具」运行一次工具，即可在这里查看使用次数和成功率。"
			/>
		);
	const names = new Map(tools.map((t) => [t.id, toolCopy(t).name]));
	const stats = toolStats(executions).sort((a, b) => b.count - a.count);
	const total = executions.length;
	const avg = Math.round(executions.reduce((sum, e) => sum + e.durationMs, 0) / total);
	const success = executions.filter((e) => e.status === "success").length;
	return (
		<Page>
			<PageHeader
				title="使用次数与成功率"
				description={`最近 ${total} 条记录中有 ${success} 次成功，成功率为 ${Math.round((success / total) * 100)}%，平均耗时 ${formatMs(avg)}。统计包含被拒绝、取消和超时的操作。`}
			/>
			<dl className="flex flex-wrap gap-x-6 gap-y-2 text-xs">
				{Object.entries(STATUS_META).map(([status, meta]) => (
					<div key={status} className="flex gap-2">
						<dt className="text-muted-foreground">{meta.label}</dt>
						<dd className="tabular-nums">
							{executions.filter((e) => e.status === status).length} 次
						</dd>
					</div>
				))}
			</dl>
			<ul>
				{stats.map((s) => (
					<li
						key={s.toolId}
						className="flex flex-wrap items-center gap-4 border-b py-3 text-xs tabular-nums"
					>
						<span className="min-w-24 flex-1 truncate text-sm font-medium" title={s.toolId}>
							{names.get(s.toolId) ?? s.toolId}
						</span>
						<span>{s.count} 次</span>
						<span>成功率 {s.successRate}%</span>
						<span className="text-muted-foreground">平均 {formatMs(s.avgMs)}</span>
					</li>
				))}
			</ul>
		</Page>
	);
}
