import { Button } from "@minds/ui";
import { RefreshCw, Wrench } from "lucide-react";
import { type ComponentType, useEffect, useState } from "react";
import { MemoryView } from "../../memory/ui/memory-view";
import { errorText, useToolsStore } from "../model/tools-store";
import { ArtifactViewer } from "./artifact-viewer";
import { DependencyGraphView } from "./dependency-graph";
import { DocsViewer } from "./docs-viewer";
import { ExecutionHistory } from "./execution-history";
import { HealthMonitor } from "./health-monitor";
import { EmptyState, SkeletonList, SlowNotice, TechnicalDetails } from "./kit";
import { PackManagement } from "./pack-management";
import { PerformanceAnalysis } from "./performance-analysis";
import { PipelineEditor } from "./pipeline-editor";
import { RecipeView } from "./recipe-view";
import { SecurityAudit } from "./security-audit";
import { ToolDetail } from "./tool-detail";
import { ToolList } from "./tool-list";
import { ToolMarketplace } from "./tool-marketplace";
import { UsageAnalytics } from "./usage-analytics";
import "./tools.css";

const MORE = [
	{
		group: "组合工具",
		items: [
			{ label: "运行已有配方", view: RecipeView },
			{ label: "连接多个工具", view: PipelineEditor },
		],
	},
	{
		group: "查阅与管理",
		items: [
			{ label: "按工具包查看", view: PackManagement },
			{ label: "设置工具权限", view: ToolMarketplace },
			{ label: "查看敏感操作", view: SecurityAudit },
			{ label: "工具说明与导入导出", view: DocsViewer },
			{ label: "查看工具依赖", view: DependencyGraphView },
			{ label: "管理记忆", view: MemoryView },
		],
	},
	{
		group: "查看使用情况",
		items: [
			{ label: "最近一次输出", view: ArtifactViewer },
			{ label: "使用次数与成功率", view: UsageAnalytics },
			{ label: "比较运行耗时", view: PerformanceAnalysis },
			{ label: "各工具最近状态", view: HealthMonitor },
		],
	},
];
const CHOICES = MORE.flatMap((group) => group.items);
const SPLIT = new Set<ComponentType>([RecipeView, PipelineEditor, DocsViewer]);

function DiscoverTools() {
	const { discoverMcp, isLoading } = useToolsStore();
	const [busy, setBusy] = useState(false);
	const [notice, setNotice] = useState<{ ok: boolean; text: string } | null>(null);

	async function discover() {
		setBusy(true);
		setNotice(null);
		try {
			const count = await discoverMcp();
			setNotice({
				ok: true,
				text: count
					? `本次找到 ${count} 个扩展工具。`
					: "没有找到扩展工具。请在设置中检查工具扩展是否已启用。",
			});
		} catch (err) {
			setNotice({ ok: false, text: errorText(err) });
		} finally {
			setBusy(false);
		}
	}

	return (
		<div className="flex flex-wrap items-center gap-2">
			<Button disabled={busy || isLoading} onClick={() => void discover()}>
				{busy ? "正在查找…" : "查找扩展工具"}
			</Button>
			{busy && <SlowNotice label="连接工具扩展需要一些时间，请稍候。" />}
			{notice && (
				<div role={notice.ok ? "status" : "alert"} className="text-xs text-muted-foreground">
					{notice.ok ? (
						notice.text
					) : (
						<>
							<p>部分扩展可能未加载。请在设置中检查扩展后重试。</p>
							<TechnicalDetails label="错误详情" value={notice.text} />
						</>
					)}
				</div>
			)}
		</div>
	);
}

function ToolsWorkspace() {
	const { tools, selectedToolId, load, isLoading, error } = useToolsStore();
	if (!tools.length) {
		if (isLoading)
			return (
				<div className="w-full">
					<SkeletonList rows={6} />
				</div>
			);
		if (error !== null) return null;
		return (
			<EmptyState
				icon={<Wrench size={20} strokeWidth={1.5} aria-hidden="true" />}
				title="还没有工具"
				description="可以在设置中添加工具扩展，再点「查找扩展工具」。"
				action={
					<Button variant="primary" onClick={() => void load()}>
						重新读取工具
					</Button>
				}
			/>
		);
	}
	return (
		<>
			<ToolList />
			<div key={selectedToolId} className="min-h-0 min-w-0 flex-1 overflow-y-auto">
				<ToolDetail />
			</div>
		</>
	);
}

function LoadFailure({
	message,
	detail,
	retry,
}: {
	message: string;
	detail: string;
	retry: () => void;
}) {
	return (
		<div role="alert" className="flex flex-wrap items-center gap-3 px-6 py-3 text-xs">
			<span className="text-destructive">{message}</span>
			<Button size="sm" onClick={retry}>
				重试
			</Button>
			<TechnicalDetails label="错误详情" value={detail} />
		</div>
	);
}

export function ToolsView() {
	const { load, isLoading, error, historyError, tools, refreshExecutions } = useToolsStore();
	const [tab, setTab] = useState("使用工具");
	const more = CHOICES.find((choice) => choice.label === tab);
	const Extra = more?.view;
	const history = tab === "使用记录";
	const catalog = tab === "使用工具";
	const needsHistory =
		history ||
		Extra === HealthMonitor ||
		Extra === UsageAnalytics ||
		Extra === PerformanceAnalysis ||
		Extra === PackManagement;

	useEffect(() => {
		void load();
	}, [load]);

	return (
		<section className="tools-view" aria-label="工具箱">
			<header className="flex flex-wrap items-center justify-between gap-3 px-6 py-4">
				<div className="flex flex-col gap-1">
					<h1 className="text-xl font-semibold">工具箱</h1>
					<p className="text-xs text-muted-foreground">
						{catalog
							? "选择要做的事，按提示填写内容并运行。结果会显示在工具下方。"
							: history
								? "查看最近的工具操作，展开一条记录核对时间和结果。"
								: "在「更多功能」中选择要查看或管理的内容。"}
					</p>
				</div>
				<div className="flex flex-wrap items-center gap-2">
					<div hidden={!catalog}>
						<DiscoverTools />
					</div>
					{(catalog || needsHistory || Extra === ToolMarketplace || Extra === SecurityAudit) && (
						<Button
							variant="ghost"
							disabled={isLoading}
							icon={<RefreshCw size={14} strokeWidth={1.5} aria-hidden="true" />}
							onClick={() => void load()}
						>
							{isLoading ? "刷新中…" : "刷新"}
						</Button>
					)}
				</div>
			</header>
			<nav className="tools-views" aria-label="工具箱功能">
				<button type="button" aria-pressed={catalog} onClick={() => setTab("使用工具")}>
					使用工具
				</button>
				<button type="button" aria-pressed={history} onClick={() => setTab("使用记录")}>
					使用记录
				</button>
				<select
					aria-label="更多功能"
					value={more?.label ?? ""}
					data-current={!!more}
					onChange={(event) => setTab(event.target.value || "使用工具")}
				>
					<option value="" disabled>
						更多功能
					</option>
					{MORE.map((group) => (
						<optgroup key={group.group} label={group.group}>
							{group.items.map(({ label }) => (
								<option key={label}>{label}</option>
							))}
						</optgroup>
					))}
				</select>
			</nav>
			{error !== null && (
				<LoadFailure
					message={
						tools.length ? "未能刷新工具箱，当前显示上一次的工具列表。" : "工具列表读取失败。"
					}
					detail={error}
					retry={() => void load()}
				/>
			)}
			<div className={catalog ? "tools-workspace" : "hidden"}>
				<ToolsWorkspace />
			</div>
			{!catalog &&
				(needsHistory && historyError !== null ? (
					<LoadFailure
						message="无法读取工具使用记录。"
						detail={historyError}
						retry={() => void refreshExecutions()}
					/>
				) : isLoading && !tools.length ? (
					<SkeletonList />
				) : Extra && SPLIT.has(Extra) ? (
					<Extra />
				) : (
					<div className="flex min-h-0 min-w-0 flex-1 overflow-y-auto" key={tab}>
						{history && <ExecutionHistory onSelect={() => setTab("使用工具")} />}
						{Extra && <Extra />}
					</div>
				))}
		</section>
	);
}
