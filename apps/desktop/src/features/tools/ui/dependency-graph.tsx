import { Button } from "@minds/ui";
import { AlertTriangle, ArrowRight, GitBranch, Network, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { type DependencyGraph, getToolDependencyGraph } from "../api/tools-api";

import { CATEGORY_LABELS, toolCopy } from "../model/tool-display";
import { readTools, type ToolCategory, useToolsStore } from "../model/tools-store";
import {
	Badge,
	EmptyState,
	Page,
	PageHeader,
	Section,
	SkeletonList,
	TechnicalDetails,
} from "./kit";

interface LayoutNode {
	id: string;
	name: string;
	category: ToolCategory;
	x: number;
	y: number;
}

function layoutGraph(graph: DependencyGraph): LayoutNode[] {
	const n = graph.nodes.length;
	if (n === 0) return [];
	if (n === 1) {
		const first = graph.nodes[0];
		if (!first) return [];
		return [{ id: first.id, name: first.name, category: first.category, x: 250, y: 180 }];
	}
	const cx = 250;
	const cy = 180;
	const rx = Math.min(200, 80 + n * 15);
	const ry = Math.min(140, 60 + n * 10);
	return graph.nodes.map((node, i) => {
		const angle = (2 * Math.PI * i) / n - Math.PI / 2;
		return {
			id: node.id,
			name: node.name,
			category: node.category,
			x: cx + rx * Math.cos(angle),
			y: cy + ry * Math.sin(angle),
		};
	});
}

export function DependencyGraphView() {
	const tools = useToolsStore((s) => s.tools);
	const labels = useMemo(
		() => new Map(tools.map((tool) => [tool.id, toolCopy(tool).name])),
		[tools],
	);
	const [graph, setGraph] = useState<DependencyGraph | null>(null);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState<string | null>(null);

	const refresh = useCallback(async () => {
		setLoading(true);
		setError(null);
		try {
			setGraph(await readTools(getToolDependencyGraph()));
		} catch (err) {
			setError(String(err));
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		void refresh();
	}, [refresh]);

	const layoutNodes = useMemo(() => (graph ? layoutGraph(graph) : []), [graph]);
	const nodeById = useMemo(() => {
		const map = new Map<string, LayoutNode>();
		for (const n of layoutNodes) map.set(n.id, n);
		return map;
	}, [layoutNodes]);

	const refreshButton = (
		<Button
			type="button"
			size="sm"
			variant="ghost"
			disabled={loading}
			icon={<RefreshCw size={14} strokeWidth={1.5} aria-hidden="true" />}
			onClick={() => void refresh()}
		>
			刷新
		</Button>
	);

	if (loading && !graph) {
		return (
			<Page>
				<PageHeader title="查看工具依赖" description="工具之间的依赖关系。" />
				<SkeletonList />
			</Page>
		);
	}

	if (error !== null) {
		return (
			<EmptyState
				icon={
					<AlertTriangle
						size={20}
						strokeWidth={1.5}
						aria-hidden="true"
						className="text-destructive"
					/>
				}
				title="无法读取工具依赖"
				description="请刷新后重试。"
				action={
					<div role="alert">
						<TechnicalDetails label="错误详情" value={error} />
						{refreshButton}
					</div>
				}
			/>
		);
	}

	if (!graph || graph.nodes.length === 0) {
		return (
			<EmptyState
				icon={<Network size={20} strokeWidth={1.5} aria-hidden="true" />}
				title="暂无依赖关系"
				description="添加工具后，可在这里查看它们需要的其他工具。"
				action={refreshButton}
			/>
		);
	}

	return (
		<Page>
			<PageHeader
				title="查看工具依赖"
				description={`共 ${graph.nodes.length} 个工具，记录了 ${graph.edges.length} 条依赖。箭头指向运行时需要的工具。`}
				actions={refreshButton}
			/>

			{graph.edges.length > 0 && (
				<details className="text-xs">
					<summary>展开关系图</summary>
					<div className="flex justify-center overflow-auto p-3">
						<svg
							viewBox="0 0 500 360"
							className="h-auto w-full max-w-xl"
							role="img"
							aria-label="工具依赖关系图"
						>
							<defs>
								<marker
									id="dep-arrow"
									markerWidth="7"
									markerHeight="5"
									refX="7"
									refY="2.5"
									orient="auto"
								>
									<polygon points="0 0, 7 2.5, 0 5" className="fill-muted-foreground" />
								</marker>
							</defs>
							{graph.edges.map((edge) => {
								const from = nodeById.get(edge.from);
								const to = nodeById.get(edge.to);
								if (!from || !to) return null;
								return (
									<line
										key={`${edge.from}-${edge.to}`}
										x1={from.x}
										y1={from.y}
										x2={to.x}
										y2={to.y}
										className="stroke-muted-foreground"
										strokeWidth="1"
										strokeOpacity={0.6}
										markerEnd="url(#dep-arrow)"
									/>
								);
							})}
							{layoutNodes.map((node) => (
								<g key={node.id}>
									<circle
										cx={node.x}
										cy={node.y}
										r={18}
										className="fill-card stroke-muted-foreground"
										strokeWidth="1.5"
									/>
									<text
										x={node.x}
										y={node.y + 32}
										textAnchor="middle"
										className="fill-foreground text-2xs"
									>
										{labels.get(node.id) ?? node.name}
									</text>
								</g>
							))}
						</svg>
					</div>
				</details>
			)}

			<div className="grid grid-cols-1 gap-4 md:grid-cols-2">
				<Section
					title={`全部工具（${graph.nodes.length}）`}
					icon={<Network size={14} strokeWidth={1.5} aria-hidden="true" />}
				>
					<ul className="flex max-h-56 flex-col overflow-y-auto">
						{graph.nodes.map((node) => (
							<li
								key={node.id}
								className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-xs transition-colors hover:bg-accent"
							>
								<span className="min-w-0 flex-1 truncate font-medium">
									{labels.get(node.id) ?? node.name}
								</span>
								<Badge tone="muted">{CATEGORY_LABELS[node.category]}</Badge>
							</li>
						))}
					</ul>
				</Section>
				<Section
					title={`需要的工具（${graph.edges.length}）`}
					icon={<GitBranch size={14} strokeWidth={1.5} aria-hidden="true" />}
				>
					{graph.edges.length === 0 ? (
						<p className="py-4 text-center text-xs text-muted-foreground">
							这些工具没有声明依赖其他工具。
						</p>
					) : (
						<ul className="flex max-h-56 flex-col overflow-y-auto">
							{graph.edges.map((edge) => (
								<li
									key={`${edge.from}-${edge.to}`}
									className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-xs transition-colors hover:bg-accent"
								>
									<span className="min-w-0 truncate font-medium">
										{labels.get(edge.from) ?? edge.from}
									</span>
									<ArrowRight
										size={14}
										strokeWidth={1.5}
										aria-hidden="true"
										className="shrink-0 text-muted-foreground"
									/>
									<span className="min-w-0 truncate">
										{labels.get(edge.to) ?? edge.to}
										{!nodeById.has(edge.to) && "（未找到）"}
									</span>
								</li>
							))}
						</ul>
					)}
				</Section>
			</div>
		</Page>
	);
}
