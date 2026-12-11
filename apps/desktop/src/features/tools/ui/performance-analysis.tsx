import { Activity, Gauge, Rabbit, Turtle, Wrench } from "lucide-react";
import { useMemo } from "react";

import type { ToolExecution } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

import { EmptyState, formatMs, Page, PageHeader, ProgressBar, Section, StatCard } from "./kit";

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
			<EmptyState
				icon={<Gauge size={18} aria-hidden="true" />}
				title="暂无性能数据"
				description="执行几次工具后，这里会展示耗时分布与 P95。"
			/>
		);
	}

	const slowest = stats[0];
	const fastest = stats[stats.length - 1];
	const maxAvg = slowest?.avgMs || 1;

	return (
		<Page>
			<PageHeader title="性能" description="各工具的平均耗时、P95 与成功率。" />
			<div className="grid grid-cols-2 gap-3 md:grid-cols-4">
				<StatCard
					label="最慢工具"
					value={formatMs(slowest?.avgMs ?? 0)}
					hint={slowest?.toolId}
					tone="danger"
					icon={<Turtle size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="最快工具"
					value={formatMs(fastest?.avgMs ?? 0)}
					hint={fastest?.toolId}
					icon={<Rabbit size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="工具数"
					value={stats.length}
					icon={<Wrench size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="总执行"
					value={stats.reduce((sum, s) => sum + s.count, 0)}
					icon={<Activity size={14} aria-hidden="true" />}
				/>
			</div>
			<Section title="按平均耗时排序" icon={<Gauge size={13} aria-hidden="true" />}>
				<ul className="flex flex-col">
					{stats.map((s) => (
						<li
							key={s.toolId}
							className="grid grid-cols-[minmax(0,1fr)_8rem_auto] items-center gap-4 rounded-lg px-2 py-2 text-xs transition-colors hover:bg-accent"
						>
							<span className="truncate font-medium" title={s.toolId}>
								{s.toolId}
							</span>
							<ProgressBar value={(s.avgMs / maxAvg) * 100} />
							<div className="flex items-center gap-4 tabular-nums text-muted-foreground">
								<span className="w-12 text-right">{s.count} 次</span>
								<span className="w-16 text-right">{formatMs(s.avgMs)}</span>
								<span className="w-20 text-right">P95 {formatMs(s.p95Ms)}</span>
								<span
									className={`w-10 text-right ${s.successRate >= 90 ? "text-foreground" : "text-destructive"}`}
								>
									{s.successRate}%
								</span>
							</div>
						</li>
					))}
				</ul>
			</Section>
		</Page>
	);
}
