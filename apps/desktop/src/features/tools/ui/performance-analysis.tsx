import { toolCopy } from "../model/tool-display";
import { toolStats } from "../model/tool-stats";
import { useToolsStore } from "../model/tools-store";
import { EmptyState, formatMs, Page, PageHeader, ProgressBar } from "./kit";
export function PerformanceAnalysis() {
	const { tools, executions } = useToolsStore();
	const stats = toolStats(executions).sort((a, b) => b.avgMs - a.avgMs);
	if (!stats.length)
		return (
			<EmptyState title="还没有耗时记录" description="运行工具后，这里会按平均耗时从长到短排列。" />
		);
	const names = new Map(tools.map((t) => [t.id, toolCopy(t).name]));
	const maxAvg = stats[0]?.avgMs || 1;
	return (
		<Page>
			<PageHeader
				title="比较运行耗时"
				description={`按平均耗时从长到短排列，包含最近 ${executions.length} 次操作的所有结果。展开一项查看更多统计。`}
			/>
			<ul>
				{stats.map((s) => (
					<li key={s.toolId} className="border-b py-3 text-xs tabular-nums">
						<details>
							<summary>
								<span className="inline-flex w-[calc(100%-1.5rem)] flex-wrap items-center gap-4 align-middle">
									<span className="min-w-24 flex-1 truncate font-medium text-sm" title={s.toolId}>
										{names.get(s.toolId) ?? s.toolId}
									</span>
									<span>{s.count} 次</span>
									<span>平均 {formatMs(s.avgMs)}</span>
								</span>
							</summary>
							<p className="py-2 text-muted-foreground">
								成功率 {s.successRate}%。
								{s.p95Ms !== undefined && <>至少 95% 的操作耗时不超过 {formatMs(s.p95Ms)}。</>}
							</p>
						</details>
						<div className="mt-2">
							<ProgressBar value={(s.avgMs / maxAvg) * 100} />
						</div>
					</li>
				))}
			</ul>
		</Page>
	);
}
