import { useCallback, useEffect, useState } from "react";

import { type DependencyGraph, getToolDependencyGraph } from "../api/tools-api";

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
			<h2 className="text-lg font-semibold">工具依赖图</h2>
			<div className="grid grid-cols-1 gap-4 md:grid-cols-2">
				<div className="flex flex-col gap-2 rounded-lg border p-4">
					<h3 className="text-sm font-medium">节点（{graph.nodes.length}）</h3>
					<div className="flex max-h-60 flex-col gap-1 overflow-y-auto">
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
					<div className="flex max-h-60 flex-col gap-1 overflow-y-auto">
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
