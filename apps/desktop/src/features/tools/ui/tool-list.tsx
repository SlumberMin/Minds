import { Button } from "@minds/ui";
import { Search, SearchX } from "lucide-react";
import { useMemo, useState } from "react";
import { CATEGORY_LABELS, toolCopy } from "../model/tool-display";
import { type ToolCategory, type ToolManifest, useToolsStore } from "../model/tools-store";
import { EmptyState } from "./kit";

export { CATEGORY_LABELS } from "../model/tool-display";

export function ToolList() {
	const tools = useToolsStore((s) => s.tools);
	const selected = useToolsStore((s) => s.selectedToolId);
	const selectTool = useToolsStore((s) => s.selectTool);
	const [query, setQuery] = useState("");
	const [category, setCategory] = useState("");
	const [limit, setLimit] = useState(100);

	const categories = useMemo(() => [...new Set(tools.map((tool) => tool.category))], [tools]);
	const groups = useMemo(() => {
		const result = new Map<ToolCategory, ToolManifest[]>();
		const term = query.trim().toLowerCase();
		for (const tool of tools) {
			if (category && category !== tool.category) continue;
			const { name, description } = toolCopy(tool);
			if (
				term &&
				![
					name,
					description,
					tool.name,
					tool.description,
					tool.id,
					CATEGORY_LABELS[tool.category],
				].some((word) => word.toLowerCase().includes(term))
			)
				continue;
			const group = result.get(tool.category) ?? [];
			group.push(tool);
			result.set(tool.category, group);
		}
		return result;
	}, [tools, category, query]);
	const count = [...groups.values()].reduce((n, list) => n + list.length, 0);
	let remaining = limit;
	return (
		<aside className="tools-catalog">
			<div className="flex flex-col gap-3 px-4 py-3">
				<label className="relative">
					<Search
						size={14}
						strokeWidth={1.5}
						className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted-foreground"
						aria-hidden="true"
					/>
					<input
						type="search"
						aria-label="搜索工具"
						placeholder="搜索名称或用途"
						value={query}
						onChange={(e) => {
							setQuery(e.target.value);
							setLimit(100);
						}}
						className="tools-field pl-8"
					/>
				</label>
				<div className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
					<select
						aria-label="按用途筛选"
						className="max-w-36 rounded-md bg-sidebar py-1 hover:bg-accent"
						value={category}
						onChange={(e) => {
							setCategory(e.target.value);
							setLimit(100);
						}}
					>
						<option value="">全部用途</option>
						{categories.map((c) => (
							<option key={c} value={c}>
								{CATEGORY_LABELS[c]}
							</option>
						))}
					</select>
					<span role="status" className="tabular-nums">
						{count} 个工具
					</span>
				</div>
			</div>
			<div className="min-h-0 overflow-y-auto px-2 pb-3" key={category + query}>
				{count === 0 ? (
					<EmptyState
						icon={<SearchX size={20} strokeWidth={1.5} aria-hidden="true" />}
						title="没有匹配的工具"
						description={
							query.trim()
								? `没有找到“${query.trim().slice(0, 60)}”，试试更短的关键词。`
								: "换一个用途试试。"
						}
						action={
							<Button
								onClick={() => {
									setQuery("");
									setCategory("");
								}}
							>
								清除筛选
							</Button>
						}
					/>
				) : (
					[...groups].map(([group, list]) => {
						if (remaining <= 0) return null;
						const visible = list.slice(0, remaining);
						remaining -= visible.length;
						return (
							<section key={group} className="mb-3">
								<h2 className="px-3 py-1 text-2xs font-medium text-muted-foreground">
									{CATEGORY_LABELS[group]}
								</h2>
								{visible.map((tool) => {
									const { name, description, unavailable } = toolCopy(tool);
									return (
										<button
											type="button"
											key={tool.id}
											className="tools-option"
											aria-current={selected === tool.id ? "true" : undefined}
											title={description}
											onClick={() => selectTool(tool.id)}
										>
											<span className="flex items-center justify-between gap-2">
												<span className="truncate font-medium">{name}</span>
												{unavailable ? (
													<span className="shrink-0 text-2xs text-muted-foreground">暂不可用</span>
												) : (
													tool.annotations.destructiveHint && (
														<span className="shrink-0 text-2xs text-destructive">可能修改数据</span>
													)
												)}
											</span>
											{description && (
												<span className="block truncate text-xs text-muted-foreground">
													{description}
												</span>
											)}
										</button>
									);
								})}
							</section>
						);
					})
				)}
				{count > limit && <Button onClick={() => setLimit(limit + 100)}>显示更多工具</Button>}
			</div>
		</aside>
	);
}
