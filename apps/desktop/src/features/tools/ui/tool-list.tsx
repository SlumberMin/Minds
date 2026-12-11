import { Search } from "lucide-react";
import { useMemo, useState } from "react";

import type { ToolCategory, ToolManifest } from "../model/tools-store";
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

const ALL_CATEGORIES = Object.keys(CATEGORY_LABELS) as ToolCategory[];

export function ToolList() {
	const tools = useToolsStore((s) => s.tools);
	const selectedToolId = useToolsStore((s) => s.selectedToolId);
	const selectTool = useToolsStore((s) => s.selectTool);
	const [query, setQuery] = useState("");
	const [categoryFilter, setCategoryFilter] = useState<ToolCategory | "all">("all");

	const filtered = useMemo(() => {
		let result = tools;
		if (categoryFilter !== "all") {
			result = result.filter((t) => t.category === categoryFilter);
		}
		if (query.trim()) {
			const q = query.toLowerCase();
			result = result.filter(
				(t) =>
					t.id.toLowerCase().includes(q) ||
					t.name.toLowerCase().includes(q) ||
					t.description.toLowerCase().includes(q),
			);
		}
		return result;
	}, [tools, query, categoryFilter]);

	const grouped = useMemo(() => {
		const groups = new Map<ToolCategory, ToolManifest[]>();
		for (const tool of filtered) {
			const group = groups.get(tool.category) || [];
			group.push(tool);
			groups.set(tool.category, group);
		}
		return groups;
	}, [filtered]);

	return (
		<div className="flex flex-col gap-2 p-4">
			<h2 className="text-lg font-semibold">工具列表</h2>

			<div className="relative">
				<Search
					size={14}
					className="absolute left-2.5 top-1/2 -translate-y-1/2 text-muted-foreground"
					aria-hidden="true"
				/>
				<input
					type="search"
					placeholder="搜索工具…"
					value={query}
					onChange={(e) => setQuery(e.target.value)}
					className="w-full rounded border bg-background py-1.5 pl-8 pr-2 text-sm"
				/>
			</div>

			<select
				value={categoryFilter}
				onChange={(e) => setCategoryFilter(e.target.value as ToolCategory | "all")}
				className="rounded border bg-background px-2 py-1 text-sm"
			>
				<option value="all">全部分类</option>
				{ALL_CATEGORIES.map((cat) => (
					<option key={cat} value={cat}>
						{CATEGORY_LABELS[cat]}
					</option>
				))}
			</select>

			<span className="text-xs text-muted-foreground">
				{filtered.length} / {tools.length} 个工具
			</span>

			<div className="flex flex-col gap-4">
				{Array.from(grouped.entries()).map(([category, categoryTools]) => (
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
											<span className="rounded bg-accent px-1.5 py-0.5 text-xs text-foreground">
												只读
											</span>
										)}
										{tool.annotations.destructiveHint && (
											<span className="rounded bg-destructive/10 px-1.5 py-0.5 text-xs text-destructive">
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
				{filtered.length === 0 && (
					<p className="py-8 text-center text-sm text-muted-foreground">没有匹配的工具</p>
				)}
			</div>
		</div>
	);
}
