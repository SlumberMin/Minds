import { useMemo } from "react";
import type { ToolCategory } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

const CATEGORY_LABELS: Record<ToolCategory, string> = {
	desktop: "桌面工具",
	developer: "开发工具",
	"file-media": "文件媒体",
	system: "系统工具",
	browser: "浏览器",
	"audio-video": "音视频",
	embedded: "嵌入式",
	web: "Web",
	notebook: "笔记本",
};

export function ToolList() {
	const tools = useToolsStore((s) => s.tools);
	const selectedToolId = useToolsStore((s) => s.selectedToolId);
	const selectTool = useToolsStore((s) => s.selectTool);

	const groupedTools = useMemo(() => {
		const groups = new Map<ToolCategory, typeof tools>();
		for (const tool of tools) {
			const group = groups.get(tool.category) || [];
			group.push(tool);
			groups.set(tool.category, group);
		}
		return groups;
	}, [tools]);

	return (
		<div className="flex flex-col gap-2 p-4">
			<h2 className="text-lg font-semibold">工具列表</h2>
			<div className="flex flex-col gap-4">
				{Array.from(groupedTools.entries()).map(([category, categoryTools]) => (
					<div key={category} className="flex flex-col gap-1">
						<h3 className="text-sm font-medium text-muted-foreground">
							{CATEGORY_LABELS[category]}
						</h3>
						<div className="flex flex-col gap-1">
							{categoryTools.map((tool) => (
								<button
									type="button"
									key={tool.id}
									onClick={() => selectTool(tool.id)}
									className={`flex flex-col items-start gap-1 rounded-lg border p-3 text-left transition-colors hover:bg-accent ${
										selectedToolId === tool.id ? "border-primary bg-accent" : "border-border"
									}`}
								>
									<div className="flex items-center gap-2">
										<span className="font-medium">{tool.name}</span>
										{tool.annotations.readOnlyHint && (
											<span className="rounded bg-green-100 px-1.5 py-0.5 text-xs text-green-700">
												只读
											</span>
										)}
										{tool.annotations.destructiveHint && (
											<span className="rounded bg-red-100 px-1.5 py-0.5 text-xs text-red-700">
												破坏性
											</span>
										)}
									</div>
									<p className="text-sm text-muted-foreground">{tool.description}</p>
									<div className="flex items-center gap-2 text-xs text-muted-foreground">
										<span>v{tool.version}</span>
										{tool.packId && <span>• {tool.packId}</span>}
									</div>
								</button>
							))}
						</div>
					</div>
				))}
			</div>
		</div>
	);
}
