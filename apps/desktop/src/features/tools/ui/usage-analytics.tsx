import { Activity, BarChart3, CheckCircle2, Timer, XCircle } from "lucide-react";
import { useMemo } from "react";

import type { ToolExecution } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

import { EmptyState, formatMs, Page, PageHeader, ProgressBar, Section, StatCard } from "./kit";

interface ToolStats {
	toolId: string;
	total: number;
	success: number;
	error: number;
	avgDurationMs: number;
}

function computeStats(executions: ToolExecution[]): ToolStats[] {
	const map = new Map<string, { total: number; success: number; error: number; sumMs: number }>();
	for (const exec of executions) {
		const entry = map.get(exec.toolId) ?? { total: 0, success: 0, error: 0, sumMs: 0 };
		entry.total++;
		if (exec.status === "success") entry.success++;
		else if (exec.status === "error") entry.error++;
		entry.sumMs += exec.durationMs;
		map.set(exec.toolId, entry);
	}
	return Array.from(map.entries())
		.map(([toolId, s]) => ({
			toolId,
			total: s.total,
			success: s.success,
			error: s.error,
			avgDurationMs: s.total > 0 ? Math.round(s.sumMs / s.total) : 0,
		}))
		.sort((a, b) => b.total - a.total);
}

export function UsageAnalytics() {
	const executions = useToolsStore((s) => s.executions);
	const stats = useMemo(() => computeStats(executions), [executions]);

	const totals = useMemo(() => {
		let total = 0;
		let success = 0;
		let error = 0;
		let sumMs = 0;
		for (const e of executions) {
			total++;
			if (e.status === "success") success++;
			else if (e.status === "error") error++;
			sumMs += e.durationMs;
		}
		return { total, success, error, sumMs };
	}, [executions]);

	if (executions.length === 0) {
		return (
			<EmptyState
				icon={<BarChart3 size={18} aria-hidden="true" />}
				title="暂无执行数据"
				description="执行工具后，这里会统计调用次数与成功率。"
			/>
		);
	}

	const successRate = Math.round((totals.success / totals.total) * 100);
	const avg = Math.round(totals.sumMs / totals.total);

	return (
		<Page>
			<PageHeader title="使用分析" description="工具调用量、成功率与平均耗时。" />
			<div className="grid grid-cols-2 gap-3 md:grid-cols-4">
				<StatCard
					label="总执行"
					value={totals.total}
					icon={<Activity size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="成功率"
					value={`${successRate}%`}
					tone={successRate < 90 ? "danger" : "default"}
					icon={<CheckCircle2 size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="失败"
					value={totals.error}
					hint={`成功 ${totals.success}`}
					tone={totals.error > 0 ? "danger" : "default"}
					icon={<XCircle size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="平均耗时"
					value={formatMs(avg)}
					icon={<Timer size={14} aria-hidden="true" />}
				/>
			</div>
			<Section title="按工具统计" icon={<BarChart3 size={13} aria-hidden="true" />}>
				<ul className="flex flex-col">
					{stats.map((s) => {
						const rate = s.total > 0 ? Math.round((s.success / s.total) * 100) : 0;
						return (
							<li
								key={s.toolId}
								className="grid grid-cols-[minmax(0,1fr)_auto_6rem] items-center gap-4 rounded-lg px-2 py-2 text-xs transition-colors hover:bg-accent"
							>
								<span className="truncate font-medium" title={s.toolId}>
									{s.toolId}
								</span>
								<div className="flex items-center gap-4 tabular-nums text-muted-foreground">
									<span className="w-12 text-right">{s.total} 次</span>
									<span
										className={`w-10 text-right ${rate < 90 ? "text-destructive" : "text-foreground"}`}
									>
										{rate}%
									</span>
									<span className="w-16 text-right">{formatMs(s.avgDurationMs)}</span>
								</div>
								<ProgressBar value={rate} tone={rate < 90 ? "danger" : "primary"} />
							</li>
						);
					})}
				</ul>
			</Section>
		</Page>
	);
}
