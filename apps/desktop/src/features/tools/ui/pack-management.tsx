import { useMemo } from "react";

import type { ToolManifest } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

interface PackInfo {
	packId: string;
	tools: ToolManifest[];
	successCount: number;
	errorCount: number;
}

export function PackManagement() {
	const tools = useToolsStore((s) => s.tools);
	const executions = useToolsStore((s) => s.executions);

	const packs = useMemo(() => {
		const grouped = new Map<string, ToolManifest[]>();
		for (const tool of tools) {
			const pack = tool.packId ?? "builtin";
			const list = grouped.get(pack) ?? [];
			list.push(tool);
			grouped.set(pack, list);
		}

		const result: PackInfo[] = [];
		for (const [packId, packTools] of grouped) {
			const toolIds = new Set(packTools.map((t) => t.id));
			let successCount = 0;
			let errorCount = 0;
			for (const exec of executions) {
				if (!toolIds.has(exec.toolId)) continue;
				if (exec.status === "success") successCount++;
				else if (exec.status === "error") errorCount++;
			}
			result.push({ packId, tools: packTools, successCount, errorCount });
		}
		return result.sort((a, b) => a.packId.localeCompare(b.packId));
	}, [tools, executions]);

	if (packs.length === 0) {
		return (
			<div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
				暂无工具包
			</div>
		);
	}

	return (
		<div className="flex flex-col gap-4 p-4">
			<h2 className="text-lg font-semibold">工具包管理</h2>
			<div className="grid grid-cols-1 gap-3 md:grid-cols-2">
				{packs.map((pack) => (
					<div key={pack.packId} className="flex flex-col gap-2 rounded-lg border p-4">
						<div className="flex items-center justify-between">
							<span className="font-medium">{pack.packId}</span>
							<span className="text-2xs text-muted-foreground">{pack.tools.length} 个工具</span>
						</div>
						<div className="flex items-center gap-3 text-xs text-muted-foreground">
							<span className="text-green-600">成功 {pack.successCount}</span>
							<span className="text-red-600">失败 {pack.errorCount}</span>
						</div>
						<div className="flex flex-wrap gap-1">
							{pack.tools.map((tool) => (
								<span
									key={tool.id}
									className="rounded bg-accent px-2 py-0.5 text-2xs text-muted-foreground"
								>
									{tool.name}
								</span>
							))}
						</div>
					</div>
				))}
			</div>
		</div>
	);
}
