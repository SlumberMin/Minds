import { Button } from "@minds/ui";
import { Download, Package, Store } from "lucide-react";
import { useMemo } from "react";

import type { ToolManifest } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

import { Badge, EmptyState, Page, PageHeader } from "./kit";

interface PackEntry {
	packId: string;
	tools: ToolManifest[];
}

const PREVIEW = 5;

export function ToolMarketplace() {
	const tools = useToolsStore((s) => s.tools);

	const packs = useMemo(() => {
		const grouped = new Map<string, ToolManifest[]>();
		for (const tool of tools) {
			const pack = tool.packId ?? "builtin";
			const list = grouped.get(pack) ?? [];
			list.push(tool);
			grouped.set(pack, list);
		}
		const entries: PackEntry[] = [];
		for (const [packId, packTools] of grouped) entries.push({ packId, tools: packTools });
		return entries.sort((a, b) => a.packId.localeCompare(b.packId));
	}, [tools]);

	return (
		<Page>
			<PageHeader
				title="工具市场"
				description="浏览可用的工具包。"
				actions={
					<span className="text-2xs tabular-nums text-muted-foreground">
						{packs.length} 个工具包
					</span>
				}
			/>
			{packs.length === 0 ? (
				<EmptyState
					icon={<Store size={18} aria-hidden="true" />}
					title="市场暂时是空的"
					description="连接 MCP 服务器或加载工具后，工具包会出现在这里。"
				/>
			) : (
				<div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3">
					{packs.map((pack) => (
						<article
							key={pack.packId}
							className="flex flex-col gap-3 rounded-xl border bg-card p-4 shadow-sm transition-colors hover:border-ring/40"
						>
							<div className="flex items-start gap-3">
								<div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground">
									<Package size={17} aria-hidden="true" />
								</div>
								<div className="flex min-w-0 flex-1 flex-col gap-0.5">
									<span className="truncate text-sm font-medium">{pack.packId}</span>
									<span className="text-2xs tabular-nums text-muted-foreground">
										{pack.tools.length} 个工具
									</span>
								</div>
							</div>
							<div className="flex flex-wrap gap-1">
								{pack.tools.slice(0, PREVIEW).map((tool) => (
									<Badge key={tool.id} tone="muted">
										{tool.name}
									</Badge>
								))}
								{pack.tools.length > PREVIEW && (
									<Badge tone="neutral">
										<span className="tabular-nums">+{pack.tools.length - PREVIEW}</span>
									</Badge>
								)}
							</div>
							<Button
								type="button"
								size="sm"
								variant="secondary"
								icon={<Download size={12} aria-hidden="true" />}
							>
								安装
							</Button>
						</article>
					))}
				</div>
			)}
		</Page>
	);
}
