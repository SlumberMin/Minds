import { packName, toolCopy } from "../model/tool-display";
import { type ToolManifest, useToolsStore } from "../model/tools-store";
import { EmptyState, Page, PageHeader } from "./kit";

export function groupPacks(tools: ToolManifest[]) {
	const packs = new Map<string, ToolManifest[]>();
	for (const tool of tools) {
		const key = packName(tool);
		const group = packs.get(key) ?? [];
		group.push(tool);
		packs.set(key, group);
	}
	return [...packs.entries()].sort(([a], [b]) => a.localeCompare(b, "zh-CN"));
}

export function PackManagement() {
	const { tools, executions } = useToolsStore();
	if (!tools.length)
		return (
			<EmptyState
				title="还没有工具包"
				description="在「使用工具」查找扩展工具后，按来源查看它们的使用情况。"
			/>
		);
	return (
		<Page>
			<PageHeader
				title="按工具包查看"
				description="展开一组查看包含哪些工具。次数来自最近 100 条使用记录。"
			/>
			{groupPacks(tools).map(([name, group]) => {
				const ids = new Set(group.map((tool) => tool.id));
				const rows = executions.filter((row) => ids.has(row.toolId));
				return (
					<details key={name} className="border-b pb-3">
						<summary className="[overflow-wrap:anywhere]">
							{name}　{group.length} 个工具
							<span className="ml-4 text-xs text-muted-foreground tabular-nums">
								{rows.length
									? `使用 ${rows.length} 次，成功 ${rows.filter((row) => row.status === "success").length} 次，失败 ${rows.filter((row) => row.status === "error").length} 次`
									: "暂无记录"}
							</span>
						</summary>
						<ul className="mt-3 flex flex-col gap-2 pl-4 text-xs text-muted-foreground">
							{group.map((tool) => (
								<li key={tool.id} className="[overflow-wrap:anywhere]">
									{toolCopy(tool).name}
								</li>
							))}
						</ul>
					</details>
				);
			})}
		</Page>
	);
}
