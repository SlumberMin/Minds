import {
	BarChart3,
	BookOpen,
	Boxes,
	ClipboardList,
	FileText,
	Heart,
	Network,
	Play,
	Shield,
	Store,
	Wrench,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { useToolsStore } from "../model/tools-store";

import { ArtifactViewer } from "./artifact-viewer";
import { DependencyGraphView } from "./dependency-graph";
import { DocsViewer } from "./docs-viewer";
import { ExecutionHistory } from "./execution-history";
import { HealthMonitor } from "./health-monitor";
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
	| "artifacts"
	| "analytics"
	| "performance"
	| "dependency"
	| "health"
	| "security"
	| "docs";

const TABS: { id: Tab; label: string; icon: React.ReactNode; group: string }[] = [
	{ id: "tools", label: "工具", icon: <Wrench size={14} />, group: "核心" },
	{ id: "recipes", label: "配方", icon: <ClipboardList size={14} />, group: "核心" },
	{ id: "pipeline", label: "管道", icon: <Play size={14} />, group: "核心" },
	{ id: "packs", label: "工具包", icon: <Boxes size={14} />, group: "管理" },
	{ id: "marketplace", label: "市场", icon: <Store size={14} />, group: "管理" },
	{ id: "docs", label: "文档", icon: <BookOpen size={14} />, group: "管理" },
	{ id: "artifacts", label: "产物", icon: <FileText size={14} />, group: "监控" },
	{ id: "analytics", label: "分析", icon: <BarChart3 size={14} />, group: "监控" },
	{ id: "performance", label: "性能", icon: <BarChart3 size={14} />, group: "监控" },
	{ id: "health", label: "健康", icon: <Heart size={14} />, group: "监控" },
	{ id: "dependency", label: "依赖", icon: <Network size={14} />, group: "分析" },
	{ id: "security", label: "安全", icon: <Shield size={14} />, group: "分析" },
];

export function ToolsView() {
	const load = useToolsStore((s) => s.load);
	const isLoading = useToolsStore((s) => s.isLoading);
	const error = useToolsStore((s) => s.error);
	const [tab, setTab] = useState<Tab>("tools");
	const tabsRef = useRef<HTMLDivElement>(null);
	const [showLeftArrow, setShowLeftArrow] = useState(false);
	const [showRightArrow, setShowRightArrow] = useState(false);

	useEffect(() => {
		void load();
	}, [load]);

	const checkScroll = useCallback(() => {
		const el = tabsRef.current;
		if (!el) return;
		setShowLeftArrow(el.scrollLeft > 0);
		setShowRightArrow(el.scrollLeft < el.scrollWidth - el.clientWidth - 1);
	}, []);

	useEffect(() => {
		checkScroll();
		const el = tabsRef.current;
		if (!el) return;
		el.addEventListener("scroll", checkScroll);
		const observer = new ResizeObserver(checkScroll);
		observer.observe(el);
		return () => {
			el.removeEventListener("scroll", checkScroll);
			observer.disconnect();
		};
	}, [checkScroll]);

	const scroll = (direction: "left" | "right") => {
		const el = tabsRef.current;
		if (!el) return;
		const amount = direction === "left" ? -150 : 150;
		el.scrollBy({ left: amount, behavior: "smooth" });
	};

	return (
		<div className="flex h-full min-h-0 min-w-0 flex-1 flex-col">
			<div className="relative flex shrink-0 items-center border-b">
				{showLeftArrow && (
					<button
						type="button"
						onClick={() => scroll("left")}
						className="absolute left-0 z-10 flex h-full items-center bg-gradient-to-r from-background to-transparent px-2"
						aria-label="向左滚动"
					>
						<span className="text-muted-foreground">‹</span>
					</button>
				)}
				<div
					ref={tabsRef}
					className="flex items-center gap-1 overflow-x-auto px-4 py-2 scrollbar-none"
				>
					{TABS.map((t) => (
						<button
							type="button"
							key={t.id}
							onClick={() => setTab(t.id)}
							className={`flex shrink-0 items-center gap-1.5 rounded-md px-3 py-1.5 text-sm transition-all ${
								tab === t.id
									? "bg-accent font-medium text-foreground shadow-sm"
									: "text-muted-foreground hover:bg-accent/50 hover:text-foreground"
							}`}
							title={t.group}
						>
							<span className="text-current">{t.icon}</span>
							<span>{t.label}</span>
						</button>
					))}
				</div>
				{showRightArrow && (
					<button
						type="button"
						onClick={() => scroll("right")}
						className="absolute right-0 z-10 flex h-full items-center bg-gradient-to-l from-background to-transparent px-2"
						aria-label="向右滚动"
					>
						<span className="text-muted-foreground">›</span>
					</button>
				)}
			</div>

			<div className="min-h-0 min-w-0 flex-1">
				{tab === "tools" && (
					<div className="flex h-full min-h-0 min-w-0">
						<div className="w-80 shrink-0 overflow-y-auto border-r">
							{error ? (
								<p className="p-4 text-sm text-destructive">{error}</p>
							) : isLoading ? (
								<div className="flex items-center justify-center p-6">
									<span className="text-2xs text-muted-foreground">正在加载工具…</span>
								</div>
							) : (
								<ToolList />
							)}
						</div>
						<div className="flex min-w-0 flex-1 flex-col overflow-y-auto">
							<div className="flex-1">
								{error ? (
									<p className="p-6 text-sm text-destructive">{error}</p>
								) : isLoading ? (
									<div className="flex flex-1 items-center justify-center p-6">
										<span className="text-2xs text-muted-foreground">正在加载工具…</span>
									</div>
								) : (
									<ToolDetail />
								)}
							</div>
							<div className="max-h-80 shrink-0 border-t overflow-y-auto">
								<ExecutionHistory />
							</div>
						</div>
					</div>
				)}

				{tab === "recipes" && (
					<div className="flex h-full min-h-0 min-w-0">
						<RecipeView />
					</div>
				)}

				{tab === "pipeline" && (
					<div className="flex h-full min-h-0 min-w-0">
						<PipelineEditor />
					</div>
				)}

				{tab === "packs" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<PackManagement />
					</div>
				)}

				{tab === "marketplace" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<ToolMarketplace />
					</div>
				)}

				{tab === "artifacts" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<ArtifactViewer />
					</div>
				)}

				{tab === "analytics" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<UsageAnalytics />
					</div>
				)}

				{tab === "performance" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<PerformanceAnalysis />
					</div>
				)}

				{tab === "dependency" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<DependencyGraphView />
					</div>
				)}

				{tab === "health" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<HealthMonitor />
					</div>
				)}

				{tab === "security" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<SecurityAudit />
					</div>
				)}

				{tab === "docs" && (
					<div className="flex h-full min-h-0 min-w-0 overflow-y-auto">
						<DocsViewer />
					</div>
				)}
			</div>
		</div>
	);
}
