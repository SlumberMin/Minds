import { toolCopy } from "../model/tool-display";
import { useToolsStore } from "../model/tools-store";
import { STATUS_META } from "./execution-history";
import { Badge, EmptyState, formatMs, Page, PageHeader } from "./kit";

export function HealthMonitor() {
	const { tools, executions } = useToolsStore();
	if (!tools.length)
		return <EmptyState title="还没有工具" description="请先在「使用工具」中查找扩展工具。" />;
	return (
		<Page>
			<PageHeader
				title="各工具最近状态"
				description="从最近 100 条使用记录中，查看每个工具上次的结果及最近 10 次的成功次数。"
			/>
			<ul>
				{tools.map((tool) => {
					const recent = executions.filter((e) => e.toolId === tool.id).slice(0, 10);
					const last = recent[0];
					const meta = last && STATUS_META[last.status];
					const { name, unavailable } = toolCopy(tool);
					return (
						<li
							key={tool.id}
							className="flex flex-wrap items-center gap-3 border-b py-3 text-xs tabular-nums"
						>
							<span className="min-w-24 flex-1 truncate text-sm font-medium" title={name}>
								{name}
							</span>
							{unavailable && <span>暂不可用</span>}
							{last && meta ? (
								<>
									<span>
										最近 {recent.length} 次中成功{" "}
										{recent.filter((e) => e.status === "success").length} 次
									</span>
									<Badge tone={meta.tone}>上次{meta.label}</Badge>
									<span className="text-muted-foreground">{formatMs(last.durationMs)}</span>
								</>
							) : (
								<span className="text-muted-foreground">暂无记录</span>
							)}
						</li>
					);
				})}
			</ul>
		</Page>
	);
}
