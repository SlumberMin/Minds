import { useMemo } from "react";

import type { ToolExecution } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

interface PerfStats {
	toolId: string;
	count: number;
	avgMs: number;
	minMs: number;
	maxMs: number;
	p95Ms: number;
	successRate: number;
}

function computePerfStats(executions: ToolExecution[]): PerfStats[] {
	const grouped = new Map<string, ToolExecution[]>();
	for (const exec of executions) {
		const list = grouped.get(exec.toolId) ?? [];
		list.push(exec);
		grouped.set(exec.toolId, list);
	}

	return Array.from(grouped.entries())
		.map(([toolId, execs]) => {
			const durations = execs.map((e) => e.durationMs).sort((a, b) => a - b);
			const successCount = execs.filter((e) => e.status === "success").length;
			const p95Index = Math.floor(durations.length * 0.95);

			return {
				toolId,
				count: execs.length,
				avgMs: Math.round(durations.reduce((a, b) => a + b, 0) / durations.length),
				minMs: durations[0] ?? 0,
				maxMs: durations[durations.length - 1] ?? 0,
				p95Ms: durations[p95Index] ?? 0,
				successRate: Math.round((successCount / execs.length) * 100),
			};
		})
		.sort((a, b) => b.avgMs - a.avgMs);
}

export function PerformanceAnalysis() {
	const executions = useToolsStore((s) => s.executions);

	const stats = useMemo(() => computePerfStats(executions), [executions]);

	if (stats.length === 0) {
		return (
			<div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
				暂无性能数据
			</div>
		);
	}

	const slowest = stats[0];
	const fastest = stats[stats.length - 1];

	return (
		<div className="flex flex-col gap-4 p-4">
			<h2 className="text-lg font-semibold">性能分析</h2>

			<div className="grid grid-cols-2 gap-3 md:grid-cols-4">
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">最慢工具</span>
					<span className="truncate text-sm font-medium">{slowest?.toolId}</span>
					<span className="text-xs text-destructive">{slowest?.avgMs}ms</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">最快工具</span>
					<span className="truncate text-sm font-medium">{fastest?.toolId}</span>
					<span className="text-xs text-foreground">{fastest?.avgMs}ms</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">工具数</span>
					<span className="text-xl font-semibold">{stats.length}</span>
				</div>
				<div className="flex flex-col gap-1 rounded-lg border p-3">
					<span className="text-2xs text-muted-foreground">总执行</span>
					<span className="text-xl font-semibold">
						{stats.reduce((sum, s) => sum + s.count, 0)}
					</span>
				</div>
			</div>

			<div className="flex flex-col gap-2">
				<h3 className="text-sm font-medium">按平均耗时排序</h3>
				<div className="flex flex-col gap-1">
					{stats.map((s) => (
						<div key={s.toolId} className="flex items-center gap-3 rounded border p-2.5">
							<span className="min-w-0 flex-1 truncate text-sm font-medium">{s.toolId}</span>
							<div className="flex items-center gap-4 text-xs text-muted-foreground">
								<span>{s.count} 次</span>
								<span>平均 {s.avgMs}ms</span>
								<span>P95 {s.p95Ms}ms</span>
								<span className={s.successRate >= 90 ? "text-foreground" : "text-destructive"}>
									{s.successRate}%
								</span>
							</div>
						</div>
					))}
				</div>
			</div>
		</div>
	);
}
