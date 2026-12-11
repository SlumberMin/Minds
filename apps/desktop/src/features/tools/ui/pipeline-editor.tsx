import { Play, Plus, Trash2 } from "lucide-react";
import { useState } from "react";

import { useToolsStore } from "../model/tools-store";

interface PipelineNode {
	id: string;
	toolId: string;
	x: number;
	y: number;
}

interface PipelineEdge {
	from: string;
	to: string;
}

export function PipelineEditor() {
	const tools = useToolsStore((s) => s.tools);
	const [nodes, setNodes] = useState<PipelineNode[]>([]);
	const [edges, setEdges] = useState<PipelineEdge[]>([]);
	const [selectedTool, setSelectedTool] = useState<string>("");
	const [pipelineName, setPipelineName] = useState("");

	const addNode = () => {
		if (!selectedTool) return;
		const newNode: PipelineNode = {
			id: `node-${Date.now()}`,
			toolId: selectedTool,
			x: 100 + nodes.length * 150,
			y: 100,
		};
		setNodes([...nodes, newNode]);
	};

	const removeNode = (id: string) => {
		setNodes(nodes.filter((n) => n.id !== id));
		setEdges(edges.filter((e) => e.from !== id && e.to !== id));
	};

	return (
		<div className="flex h-full min-h-0">
			<div className="flex w-64 shrink-0 flex-col border-r">
				<div className="border-b p-3">
					<h2 className="mb-2 text-sm font-semibold">管道编辑器</h2>
					<input
						type="text"
						placeholder="管道名称"
						value={pipelineName}
						onChange={(e) => setPipelineName(e.target.value)}
						className="w-full rounded border bg-background px-2 py-1 text-xs"
					/>
				</div>
				<div className="flex-1 overflow-y-auto p-3">
					<h3 className="mb-2 text-xs font-medium text-muted-foreground">添加工具</h3>
					<select
						value={selectedTool}
						onChange={(e) => setSelectedTool(e.target.value)}
						className="mb-2 w-full rounded border bg-background px-2 py-1 text-xs"
					>
						<option value="">选择工具…</option>
						{tools.map((tool) => (
							<option key={tool.id} value={tool.id}>
								{tool.name}
							</option>
						))}
					</select>
					<button
						type="button"
						onClick={addNode}
						disabled={!selectedTool}
						className="flex w-full items-center justify-center gap-1 rounded bg-primary px-2 py-1 text-xs text-primary-foreground disabled:opacity-50"
					>
						<Plus size={12} aria-hidden="true" />
						添加节点
					</button>
				</div>
				<div className="border-t p-3">
					<button
						type="button"
						className="flex w-full items-center justify-center gap-1 rounded bg-primary px-2 py-1.5 text-xs text-primary-foreground"
					>
						<Play size={12} aria-hidden="true" />
						运行管道
					</button>
				</div>
			</div>

			<div className="relative flex-1 overflow-auto bg-accent/20">
				<svg className="absolute inset-0 h-full w-full" aria-label="管道连接线">
					{edges.map((edge) => {
						const fromNode = nodes.find((n) => n.id === edge.from);
						const toNode = nodes.find((n) => n.id === edge.to);
						if (!fromNode || !toNode) return null;
						return (
							<line
								key={`${edge.from}-${edge.to}`}
								x1={fromNode.x + 60}
								y1={fromNode.y + 25}
								x2={toNode.x}
								y2={toNode.y + 25}
								stroke="currentColor"
								strokeWidth="2"
								className="text-muted-foreground"
								markerEnd="url(#arrowhead)"
							/>
						);
					})}
					<defs>
						<marker
							id="arrowhead"
							markerWidth="10"
							markerHeight="7"
							refX="10"
							refY="3.5"
							orient="auto"
						>
							<polygon points="0 0, 10 3.5, 0 7" fill="currentColor" />
						</marker>
					</defs>
				</svg>

				{nodes.map((node) => {
					const tool = tools.find((t) => t.id === node.toolId);
					return (
						<div
							key={node.id}
							className="absolute flex h-12 w-32 flex-col items-center justify-center rounded-lg border bg-background shadow-sm"
							style={{ left: node.x, top: node.y }}
						>
							<span className="truncate px-2 text-xs font-medium">{tool?.name}</span>
							<button
								type="button"
								onClick={() => removeNode(node.id)}
								className="absolute -right-1 -top-1 rounded-full bg-destructive p-0.5 text-destructive-foreground"
							>
								<Trash2 size={10} aria-hidden="true" />
							</button>
						</div>
					);
				})}

				{nodes.length === 0 && (
					<div className="flex h-full items-center justify-center text-sm text-muted-foreground">
						添加工具节点开始构建管道
					</div>
				)}
			</div>
		</div>
	);
}
