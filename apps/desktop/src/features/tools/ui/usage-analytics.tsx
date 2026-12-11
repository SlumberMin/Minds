import { useMemo } from "react";

import type { ToolExecution } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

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

	const successRate = totals.total > 0 ? Math.round((totals.success / totals.total) * 100) : 0;

	if (executions.length === 0) {
		return (
			<div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
				暂无执行数据
			</div>
		);
	}

	return (
		<div className="flex flex-col gap-4 p-4">
			<h2 className="text-lg font-semibold">使用分析</h2>

			<div className="grid grid-cols-2 gap-3 md:grid-cols-4">
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">总执行</span>
					<span className="text-xl font-semibold">{totals.total}</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">成功率</span>
					<span className="text-xl font-semibold text-green-600">{successRate}%</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">成功 / 失败</span>
					<span className="text-xl font-semibold">
						{totals.success} / {totals.error}
					</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">平均耗时</span>
					<span className="text-xl font-semibold">
						{totals.total > 0 ? Math.round(totals.sumMs / totals.total) : 0}ms
					</span>
				</div>
			</div>

			<div className="flex flex-col gap-2">
				<h3 className="text-sm font-medium">按工具统计</h3>
				<div className="flex flex-col gap-1">
					{stats.map((s) => {
						const rate = s.total > 0 ? Math.round((s.success / s.total) * 100) : 0;
						return (
							<div key={s.toolId} className="flex items-center gap-3 rounded border p-2.5">
								<span className="min-w-0 flex-1 truncate text-sm font-medium">{s.toolId}</span>
								<div className="flex items-center gap-3 text-xs text-muted-foreground">
									<span>{s.total} 次</span>
									<span className="text-green-600">{rate}%</span>
									<span>{s.avgDurationMs}ms</span>
								</div>
								<div className="h-1.5 w-20 overflow-hidden rounded-full bg-accent">
									<div className="h-full bg-green-500" style={{ width: `${rate}%` }} />
								</div>
							</div>
						);
					})}
				</div>
			</div>
		</div>
	);
}
