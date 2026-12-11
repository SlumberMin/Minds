import { Button } from "@minds/ui";
import { AlertTriangle, ArrowRight, GitBranch, Network, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { type DependencyGraph, getToolDependencyGraph } from "../api/tools-api";

import { Badge, EmptyState, Page, PageHeader, Section, Skeleton } from "./kit";

interface LayoutNode {
	id: string;
	name: string;
	category: string;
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
	const [graph, setGraph] = useState<DependencyGraph | null>(null);
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState<string | null>(null);

	const refresh = useCallback(async () => {
		setLoading(true);
		setError(null);
		try {
			setGraph(await getToolDependencyGraph());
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
			icon={<RefreshCw size={13} aria-hidden="true" />}
			onClick={() => void refresh()}
		>
			刷新
		</Button>
	);

	if (loading && !graph) {
		return (
			<Page>
				<PageHeader title="依赖" description="工具之间的依赖关系。" />
				<div role="status" aria-busy="true" aria-label="加载中" className="flex flex-col gap-3">
					<Skeleton className="h-72 w-full rounded-xl" />
					<div className="grid grid-cols-2 gap-3">
						<Skeleton className="h-32 rounded-xl" />
						<Skeleton className="h-32 rounded-xl" />
					</div>
				</div>
			</Page>
		);
	}

	if (error) {
		return (
			<EmptyState
				icon={<AlertTriangle size={18} aria-hidden="true" className="text-destructive" />}
				title="依赖图加载失败"
				description={error}
				action={refreshButton}
			/>
		);
	}

	if (!graph || graph.nodes.length === 0) {
		return (
			<EmptyState
				icon={<Network size={18} aria-hidden="true" />}
				title="暂无依赖关系"
				description="工具声明 dependencies 后，会在这里绘制成图。"
				action={refreshButton}
			/>
		);
	}

	return (
		<Page>
			<PageHeader
				title="依赖"
				description={`${graph.nodes.length} 个节点 · ${graph.edges.length} 条依赖`}
				actions={refreshButton}
			/>

			<div className="flex justify-center rounded-xl border bg-card p-4 shadow-sm">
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
								className="fill-card stroke-ring"
								strokeWidth="1.5"
							/>
							<text
								x={node.x}
								y={node.y + 32}
								textAnchor="middle"
								className="fill-foreground"
								fontSize="10"
							>
								{node.name}
							</text>
						</g>
					))}
				</svg>
			</div>

			<div className="grid grid-cols-1 gap-4 md:grid-cols-2">
				<Section
					title={`节点 · ${graph.nodes.length}`}
					icon={<Network size={13} aria-hidden="true" />}
				>
					<ul className="flex max-h-56 flex-col overflow-y-auto">
						{graph.nodes.map((node) => (
							<li
								key={node.id}
								className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-xs transition-colors hover:bg-accent"
							>
								<span className="min-w-0 flex-1 truncate font-medium">{node.name}</span>
								<Badge tone="muted">{node.category}</Badge>
							</li>
						))}
					</ul>
				</Section>
				<Section
					title={`依赖 · ${graph.edges.length}`}
					icon={<GitBranch size={13} aria-hidden="true" />}
				>
					{graph.edges.length === 0 ? (
						<p className="py-4 text-center text-xs text-muted-foreground">工具之间没有依赖</p>
					) : (
						<ul className="flex max-h-56 flex-col overflow-y-auto">
							{graph.edges.map((edge) => (
								<li
									key={`${edge.from}-${edge.to}`}
									className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-xs transition-colors hover:bg-accent"
								>
									<span className="min-w-0 truncate font-medium">{edge.from}</span>
									<ArrowRight
										size={12}
										aria-hidden="true"
										className="shrink-0 text-muted-foreground"
									/>
									<span className="min-w-0 truncate">{edge.to}</span>
								</li>
							))}
						</ul>
					)}
				</Section>
			</div>
		</Page>
	);
}
