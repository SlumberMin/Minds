import { Boxes, CheckCircle2, Package, XCircle } from "lucide-react";
import { useMemo } from "react";

import type { ToolManifest } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

import { Badge, EmptyState, Page, PageHeader, StatCard } from "./kit";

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
			<EmptyState
				icon={<Boxes size={18} aria-hidden="true" />}
				title="暂无工具包"
				description="加载或发现工具后，会按工具包自动归组。"
			/>
		);
	}

	const totalOk = packs.reduce((s, p) => s + p.successCount, 0);
	const totalErr = packs.reduce((s, p) => s + p.errorCount, 0);

	return (
		<Page>
			<PageHeader title="工具包" description="按来源分组的工具，以及各组的执行情况。" />
			<div className="grid grid-cols-3 gap-3">
				<StatCard
					label="工具包"
					value={packs.length}
					icon={<Boxes size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="成功执行"
					value={totalOk}
					icon={<CheckCircle2 size={14} aria-hidden="true" />}
				/>
				<StatCard
					label="失败执行"
					value={totalErr}
					tone={totalErr > 0 ? "danger" : "default"}
					icon={<XCircle size={14} aria-hidden="true" />}
				/>
			</div>
			<div className="grid grid-cols-1 gap-3 md:grid-cols-2">
				{packs.map((pack) => (
					<article
						key={pack.packId}
						className="flex flex-col gap-3 rounded-xl border bg-card p-4 shadow-sm transition-colors hover:border-ring/40"
					>
						<div className="flex items-center gap-3">
							<div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground">
								<Package size={15} aria-hidden="true" />
							</div>
							<div className="flex min-w-0 flex-1 flex-col">
								<span className="truncate text-sm font-medium">{pack.packId}</span>
								<span className="text-2xs tabular-nums text-muted-foreground">
									{pack.tools.length} 个工具
								</span>
							</div>
							<Badge tone="muted">
								<span className="tabular-nums">成功 {pack.successCount}</span>
							</Badge>
							{pack.errorCount > 0 && (
								<Badge tone="danger">
									<span className="tabular-nums">失败 {pack.errorCount}</span>
								</Badge>
							)}
						</div>
						<div className="flex flex-wrap gap-1">
							{pack.tools.map((tool) => (
								<Badge key={tool.id} tone="neutral">
									{tool.name}
								</Badge>
							))}
						</div>
					</article>
				))}
			</div>
		</Page>
	);
}
