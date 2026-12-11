import { useEffect, useState } from "react";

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

const TABS: { id: Tab; label: string }[] = [
	{ id: "tools", label: "工具" },
	{ id: "recipes", label: "配方" },
	{ id: "pipeline", label: "管道" },
	{ id: "packs", label: "工具包" },
	{ id: "marketplace", label: "市场" },
	{ id: "artifacts", label: "产物" },
	{ id: "analytics", label: "分析" },
	{ id: "performance", label: "性能" },
	{ id: "dependency", label: "依赖" },
	{ id: "health", label: "健康" },
	{ id: "security", label: "安全" },
	{ id: "docs", label: "文档" },
];

export function ToolsView() {
	const load = useToolsStore((s) => s.load);
	const isLoading = useToolsStore((s) => s.isLoading);
	const error = useToolsStore((s) => s.error);
	const [tab, setTab] = useState<Tab>("tools");

	useEffect(() => {
		void load();
	}, [load]);

	return (
		<div className="flex h-full min-h-0 min-w-0 flex-1 flex-col">
			<div className="flex shrink-0 items-center gap-1 overflow-x-auto border-b px-4 py-2">
				{TABS.map((t) => (
					<button
						type="button"
						key={t.id}
						onClick={() => setTab(t.id)}
						className={`shrink-0 rounded-md px-3 py-1 text-sm transition-colors ${
							tab === t.id
								? "bg-accent font-medium text-foreground"
								: "text-muted-foreground hover:bg-accent/50"
						}`}
					>
						{t.label}
					</button>
				))}
			</div>

			{tab === "tools" && (
				<div className="flex min-h-0 min-w-0 flex-1">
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
				<div className="flex min-h-0 min-w-0 flex-1">
					<RecipeView />
				</div>
			)}

			{tab === "pipeline" && (
				<div className="flex min-h-0 min-w-0 flex-1">
					<PipelineEditor />
				</div>
			)}

			{tab === "packs" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<PackManagement />
				</div>
			)}

			{tab === "marketplace" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<ToolMarketplace />
				</div>
			)}

			{tab === "artifacts" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<ArtifactViewer />
				</div>
			)}

			{tab === "analytics" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<UsageAnalytics />
				</div>
			)}

			{tab === "performance" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<PerformanceAnalysis />
				</div>
			)}

			{tab === "dependency" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<DependencyGraphView />
				</div>
			)}

			{tab === "health" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<HealthMonitor />
				</div>
			)}

			{tab === "security" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<SecurityAudit />
				</div>
			)}

			{tab === "docs" && (
				<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto">
					<DocsViewer />
				</div>
			)}
		</div>
	);
}
