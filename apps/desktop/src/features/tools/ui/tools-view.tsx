import { Button } from "@minds/ui";
import type { LucideIcon } from "lucide-react";
import {
	AlertTriangle,
	BarChart3,
	BookOpen,
	Boxes,
	Brain,
	ClipboardList,
	FileText,
	Gauge,
	HeartPulse,
	Network,
	Shield,
	Store,
	Workflow,
	Wrench,
} from "lucide-react";
import type { ReactNode } from "react";
import { useEffect, useState } from "react";

import { MemoryView } from "../../memory/ui/memory-view";
import { useToolsStore } from "../model/tools-store";

import { ArtifactViewer } from "./artifact-viewer";
import { DependencyGraphView } from "./dependency-graph";
import { DocsViewer } from "./docs-viewer";
import { ExecutionHistory } from "./execution-history";
import { HealthMonitor } from "./health-monitor";
import { EmptyState, SkeletonList } from "./kit";
import { PackManagement } from "./pack-management";
import { PerformanceAnalysis } from "./performance-analysis";
import { PipelineEditor } from "./pipeline-editor";
import { RecipeView } from "./recipe-view";
import { SecurityAudit } from "./security-audit";
import { ToolDetail } from "./tool-detail";
import { ToolList } from "./tool-list";
import { ToolMarketplace } from "./tool-marketplace";
import { UsageAnalytics } from "./usage-analytics";

type Tab =
	| "tools"
	| "recipes"
	| "pipeline"
	| "packs"
	| "marketplace"
	| "docs"
	| "artifacts"
	| "analytics"
	| "performance"
	| "health"
	| "dependency"
	| "security"
	| "memory";

interface NavItem {
	id: Tab;
	label: string;
	icon: LucideIcon;
}

const GROUPS: { label: string; items: NavItem[] }[] = [
	{
		label: "核心",
		items: [
			{ id: "tools", label: "工具", icon: Wrench },
			{ id: "recipes", label: "配方", icon: ClipboardList },
			{ id: "pipeline", label: "管道", icon: Workflow },
			{ id: "memory", label: "记忆", icon: Brain },
		],
	},
	{
		label: "管理",
		items: [
			{ id: "packs", label: "工具包", icon: Boxes },
			{ id: "marketplace", label: "市场", icon: Store },
			{ id: "docs", label: "文档", icon: BookOpen },
		],
	},
	{
		label: "监控",
		items: [
			{ id: "artifacts", label: "产物", icon: FileText },
			{ id: "analytics", label: "使用分析", icon: BarChart3 },
			{ id: "performance", label: "性能", icon: Gauge },
			{ id: "health", label: "健康", icon: HeartPulse },
		],
	},
	{
		label: "分析",
		items: [
			{ id: "dependency", label: "依赖", icon: Network },
			{ id: "security", label: "安全", icon: Shield },
		],
	},
];

/** Views that manage their own split layout and scrolling. */
const SPLIT_VIEWS: Partial<Record<Tab, () => ReactNode>> = {
	recipes: () => <RecipeView />,
	pipeline: () => <PipelineEditor />,
	docs: () => <DocsViewer />,
	security: () => <SecurityAudit />,
};

const SCROLL_VIEWS: Partial<Record<Tab, () => ReactNode>> = {
	packs: () => <PackManagement />,
	marketplace: () => <ToolMarketplace />,
	artifacts: () => <ArtifactViewer />,
	analytics: () => <UsageAnalytics />,
	performance: () => <PerformanceAnalysis />,
	health: () => <HealthMonitor />,
	dependency: () => <DependencyGraphView />,
	memory: () => <MemoryView />,
};

function SubNav({ tab, onSelect }: { tab: Tab; onSelect: (tab: Tab) => void }) {
	return (
		<nav
			aria-label="工具工作区"
			className="flex w-44 shrink-0 flex-col gap-4 overflow-y-auto border-r px-2 py-3"
		>
			{GROUPS.map((group) => (
				<div key={group.label} className="flex flex-col gap-0.5">
					<span className="px-2 pb-1 text-2xs font-medium uppercase tracking-wide text-muted-foreground">
						{group.label}
					</span>
					{group.items.map((item) => {
						const Icon = item.icon;
						const active = item.id === tab;
						return (
							<button
								type="button"
								key={item.id}
								onClick={() => onSelect(item.id)}
								aria-current={active ? "page" : undefined}
								className={`flex items-center gap-2 rounded-lg px-2 py-1.5 text-left text-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
									active
										? "bg-[var(--tint-soft)] font-medium text-[var(--tint)]"
										: "text-muted-foreground hover:bg-accent hover:text-foreground"
								}`}
							>
								<Icon size={14} aria-hidden="true" className="shrink-0" />
								<span className="truncate">{item.label}</span>
							</button>
						);
					})}
				</div>
			))}
		</nav>
	);
}

function ToolsWorkspace() {
	const load = useToolsStore((s) => s.load);
	const isLoading = useToolsStore((s) => s.isLoading);
	const error = useToolsStore((s) => s.error);
	const toolCount = useToolsStore((s) => s.tools.length);

	// A load error with nothing loaded blocks the whole workspace; execution
	// errors (tools already present) are shown inline by ToolDetail.
	if (error && toolCount === 0) {
		return (
			<EmptyState
				icon={<AlertTriangle size={18} aria-hidden="true" className="text-destructive" />}
				title="工具加载失败"
				description={error}
				action={
					<Button type="button" size="sm" variant="secondary" onClick={() => void load()}>
						重试
					</Button>
				}
			/>
		);
	}

	return (
		<div className="flex h-full min-h-0 min-w-0 flex-1">
			<div className="w-80 shrink-0 overflow-y-auto border-r">
				{isLoading && toolCount === 0 ? <SkeletonList rows={6} /> : <ToolList />}
			</div>
			<div className="flex min-w-0 flex-1 flex-col">
				<div className="min-h-0 flex-1 overflow-y-auto">
					{isLoading && toolCount === 0 ? <SkeletonList rows={4} /> : <ToolDetail />}
				</div>
				<div className="max-h-72 shrink-0 overflow-y-auto border-t">
					<ExecutionHistory />
				</div>
			</div>
		</div>
	);
}

export function ToolsView() {
	const load = useToolsStore((s) => s.load);
	const [tab, setTab] = useState<Tab>("tools");

	useEffect(() => {
		void load();
	}, [load]);

	const split = SPLIT_VIEWS[tab];
	const scroll = SCROLL_VIEWS[tab];

	return (
		<div className="flex h-full min-h-0 min-w-0 flex-1">
			<SubNav tab={tab} onSelect={setTab} />
			<main className="flex min-h-0 min-w-0 flex-1">
				{tab === "tools" && <ToolsWorkspace />}
				{split && <div className="flex h-full min-h-0 min-w-0 flex-1">{split()}</div>}
				{scroll && (
					<div className="flex h-full min-h-0 min-w-0 flex-1 overflow-y-auto">{scroll()}</div>
				)}
			</main>
		</div>
	);
}
