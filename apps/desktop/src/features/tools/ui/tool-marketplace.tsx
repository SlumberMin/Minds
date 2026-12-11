import { Download, Package } from "lucide-react";
import { useMemo } from "react";

import type { ToolManifest } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

interface PackEntry {
	packId: string;
	tools: ToolManifest[];
	description: string;
}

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
		for (const [packId, packTools] of grouped) {
			entries.push({
				packId,
				tools: packTools,
				description: `${packTools.length} 个工具`,
			});
		}
		return entries.sort((a, b) => a.packId.localeCompare(b.packId));
	}, [tools]);

	return (
		<div className="flex flex-col gap-4 p-4">
			<div className="flex items-center justify-between">
				<h2 className="text-lg font-semibold">工具市场</h2>
				<span className="text-xs text-muted-foreground">{packs.length} 个工具包</span>
			</div>

			<div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
				{packs.map((pack) => (
					<div
						key={pack.packId}
						className="flex flex-col gap-3 rounded-lg border p-4 transition-colors hover:border-primary"
					>
						<div className="flex items-start gap-3">
							<div className="flex h-10 w-10 items-center justify-center rounded-lg bg-accent">
								<Package size={20} className="text-muted-foreground" aria-hidden="true" />
							</div>
							<div className="flex min-w-0 flex-1 flex-col gap-1">
								<span className="truncate font-medium">{pack.packId}</span>
								<span className="text-xs text-muted-foreground">{pack.description}</span>
							</div>
						</div>

						<div className="flex flex-wrap gap-1">
							{pack.tools.slice(0, 5).map((tool) => (
								<span
									key={tool.id}
									className="rounded bg-accent px-1.5 py-0.5 text-2xs text-muted-foreground"
								>
									{tool.name}
								</span>
							))}
							{pack.tools.length > 5 && (
								<span className="text-2xs text-muted-foreground">+{pack.tools.length - 5}</span>
							)}
						</div>

						<div className="flex items-center gap-2">
							<button
								type="button"
								className="flex flex-1 items-center justify-center gap-1 rounded bg-primary px-2 py-1 text-xs text-primary-foreground transition-colors hover:bg-primary/90"
							>
								<Download size={12} aria-hidden="true" />
								安装
							</button>
						</div>
					</div>
				))}
			</div>
		</div>
	);
}
