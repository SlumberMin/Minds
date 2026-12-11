import { useCallback, useEffect, useMemo, useState } from "react";

import { type DependencyGraph, getToolDependencyGraph } from "../api/tools-api";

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
		return [{ id: first.id, name: first.name, category: first.category, x: 200, y: 150 }];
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
			const data = await getToolDependencyGraph();
			setGraph(data);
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

	if (loading) {
		return (
			<div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
				加载中…
			</div>
		);
	}

	if (error) {
		return (
			<div className="flex flex-1 items-center justify-center p-8 text-sm text-destructive">
				{error}
			</div>
		);
	}

	if (!graph || graph.nodes.length === 0) {
		return (
			<div className="flex flex-1 items-center justify-center p-8 text-sm text-muted-foreground">
				暂无依赖关系
			</div>
		);
	}

	return (
		<div className="flex flex-col gap-4 p-4">
			<div className="flex items-center justify-between">
				<h2 className="text-lg font-semibold">工具依赖图</h2>
				<span className="text-xs text-muted-foreground">
					{graph.nodes.length} 节点 · {graph.edges.length} 依赖
				</span>
			</div>

			<div className="flex justify-center rounded-lg border bg-accent/20 p-4">
				<svg viewBox="0 0 500 360" className="h-auto w-full max-w-lg" aria-label="工具依赖关系图">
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
								className="fill-background stroke-border"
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
				<div className="flex flex-col gap-2 rounded-lg border p-4">
					<h3 className="text-sm font-medium">节点（{graph.nodes.length}）</h3>
					<div className="flex max-h-48 flex-col gap-1 overflow-y-auto">
						{graph.nodes.map((node) => (
							<div
								key={node.id}
								className="flex items-center justify-between rounded bg-accent px-2 py-1 text-xs"
							>
								<span className="font-medium">{node.name}</span>
								<span className="text-muted-foreground">{node.category}</span>
							</div>
						))}
					</div>
				</div>
				<div className="flex flex-col gap-2 rounded-lg border p-4">
					<h3 className="text-sm font-medium">依赖（{graph.edges.length}）</h3>
					<div className="flex max-h-48 flex-col gap-1 overflow-y-auto">
						{graph.edges.length === 0 ? (
							<p className="text-xs text-muted-foreground">无依赖关系</p>
						) : (
							graph.edges.map((edge) => (
								<div
									key={`${edge.from}-${edge.to}`}
									className="flex items-center gap-2 rounded bg-accent px-2 py-1 text-xs"
								>
									<span className="font-medium">{edge.from}</span>
									<span className="text-muted-foreground">→</span>
									<span>{edge.to}</span>
								</div>
							))
						)}
					</div>
				</div>
			</div>
		</div>
	);
}
