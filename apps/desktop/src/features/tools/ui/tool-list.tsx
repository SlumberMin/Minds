import { Button } from "@minds/ui";
import { RefreshCw, Search, SearchX } from "lucide-react";
import { useMemo, useState } from "react";

import type { ToolCategory, ToolManifest } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

import { Badge, EmptyState } from "./kit";

export const CATEGORY_LABELS: Record<ToolCategory, string> = {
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

const CHIP_BASE =
	"shrink-0 rounded-full border px-2.5 py-0.5 text-2xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring";
const CHIP_ON = "border-transparent bg-[var(--tint-soft)] text-[var(--tint)]";
const CHIP_OFF = "bg-card text-muted-foreground hover:bg-accent hover:text-foreground";

function ToolRow({
	tool,
	selected,
	onSelect,
}: {
	tool: ToolManifest;
	selected: boolean;
	onSelect: () => void;
}) {
	return (
		<button
			type="button"
			onClick={onSelect}
			aria-current={selected ? "true" : undefined}
			className={`flex w-full flex-col gap-0.5 rounded-lg px-2.5 py-2 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
				selected ? "bg-[var(--tint-soft)]" : "hover:bg-accent"
			}`}
		>
			<div className="flex min-w-0 items-center gap-1.5">
				<span
					className={`min-w-0 flex-1 truncate text-sm font-medium ${selected ? "text-[var(--tint)]" : ""}`}
				>
					{tool.name}
				</span>
				{tool.annotations.readOnlyHint && <Badge tone="muted">只读</Badge>}
				{tool.annotations.destructiveHint && <Badge tone="danger">破坏性</Badge>}
			</div>
			<p className="truncate text-xs text-muted-foreground">{tool.description}</p>
			<span className="truncate text-2xs tabular-nums text-muted-foreground">
				v{tool.version}
				{tool.packId && ` ${tool.packId}`}
			</span>
		</button>
	);
}

function DiscoverTools() {
	const discover = useToolsStore((s) => s.discoverMcp);
	const [busy, setBusy] = useState(false);
	const [notice, setNotice] = useState<{ text: string; ok: boolean } | null>(null);

	async function refresh() {
		setBusy(true);
		setNotice(null);
		try {
			const count = await discover();
			setNotice({ ok: true, text: `已发现 ${count} 个 MCP 工具` });
		} catch (err) {
			setNotice({ ok: false, text: String(err) });
		} finally {
			setBusy(false);
		}
	}

	return (
		<>
			<Button
				type="button"
				size="sm"
				variant="secondary"
				disabled={busy}
				icon={<RefreshCw size={13} aria-hidden="true" />}
				onClick={refresh}
			>
				{busy ? "发现中…" : "发现 MCP 工具"}
			</Button>
			{notice && (
				<p
					role={notice.ok ? "status" : "alert"}
					className={notice.ok ? "text-xs text-muted-foreground" : "text-xs text-destructive"}
				>
					{notice.text}
				</p>
			)}
		</>
	);
}

export function ToolList() {
	const tools = useToolsStore((s) => s.tools);
	const selectedToolId = useToolsStore((s) => s.selectedToolId);
	const selectTool = useToolsStore((s) => s.selectTool);
	const [query, setQuery] = useState("");
	const [categoryFilter, setCategoryFilter] = useState<ToolCategory | "all">("all");

	const presentCategories = useMemo(
		() => ALL_CATEGORIES.filter((c) => tools.some((t) => t.category === c)),
		[tools],
	);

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
			const group = groups.get(tool.category) ?? [];
			group.push(tool);
			groups.set(tool.category, group);
		}
		return groups;
	}, [filtered]);

	const chips: { id: ToolCategory | "all"; label: string }[] = [
		{ id: "all", label: "全部" },
		...presentCategories.map((c) => ({ id: c, label: CATEGORY_LABELS[c] })),
	];

	return (
		<div className="flex flex-col gap-3 p-3">
			<div className="flex items-baseline justify-between px-1">
				<h2 className="text-sm font-semibold tracking-tight">工具</h2>
				<span className="text-2xs tabular-nums text-muted-foreground">
					{filtered.length} / {tools.length}
				</span>
			</div>

			<DiscoverTools />
			<div className="relative">
				<Search
					size={14}
					className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-muted-foreground"
					aria-hidden="true"
				/>
				<input
					type="search"
					aria-label="搜索工具"
					placeholder="搜索名称、ID 或描述…"
					value={query}
					onChange={(e) => setQuery(e.target.value)}
					className="w-full rounded-lg border bg-card py-1.5 pl-8 pr-2 text-xs transition-colors placeholder:text-muted-foreground focus-visible:border-ring focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/30"
				/>
			</div>

			<fieldset className="flex flex-wrap gap-1">
				<legend className="sr-only">按分类筛选</legend>
				{chips.map((chip) => {
					const on = categoryFilter === chip.id;
					return (
						<button
							type="button"
							key={chip.id}
							aria-pressed={on}
							onClick={() => setCategoryFilter(chip.id)}
							className={`${CHIP_BASE} ${on ? CHIP_ON : CHIP_OFF}`}
						>
							{chip.label}
						</button>
					);
				})}
			</fieldset>

			{filtered.length === 0 ? (
				<EmptyState
					icon={<SearchX size={18} aria-hidden="true" />}
					title={tools.length === 0 ? "还没有工具" : "没有匹配的工具"}
					description={tools.length === 0 ? "可在上方发现 MCP 工具" : "换个关键词或分类试试"}
					action={
						tools.length > 0 ? (
							<Button
								type="button"
								size="sm"
								variant="secondary"
								onClick={() => {
									setQuery("");
									setCategoryFilter("all");
								}}
							>
								清除筛选
							</Button>
						) : undefined
					}
				/>
			) : (
				<div className="flex flex-col gap-3">
					{Array.from(grouped.entries()).map(([category, categoryTools]) => (
						<section key={category} className="flex flex-col gap-0.5">
							<h3 className="flex items-center justify-between px-2.5 pb-1 text-2xs font-medium uppercase tracking-wide text-muted-foreground">
								<span>{CATEGORY_LABELS[category]}</span>
								<span className="tabular-nums">{categoryTools.length}</span>
							</h3>
							{categoryTools.map((tool) => (
								<ToolRow
									key={tool.id}
									tool={tool}
									selected={selectedToolId === tool.id}
									onSelect={() => selectTool(tool.id)}
								/>
							))}
						</section>
					))}
				</div>
			)}
		</div>
	);
}
