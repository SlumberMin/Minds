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

const NODE_W = 160;
const NODE_H = 56;

export function PipelineEditor() {
	const tools = useToolsStore((s) => s.tools);
	const [nodes, setNodes] = useState<PipelineNode[]>([]);
	const [edges, setEdges] = useState<PipelineEdge[]>([]);
	const [selectedTool, setSelectedTool] = useState("");
	const [pipelineName, setPipelineName] = useState("");
	const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
	const [connectFrom, setConnectFrom] = useState<string | null>(null);

	const addNode = () => {
		if (!selectedTool) return;
		const col = nodes.length % 4;
		const row = Math.floor(nodes.length / 4);
		const newNode: PipelineNode = {
			id: `node-${Date.now()}`,
			toolId: selectedTool,
			x: 80 + col * 200,
			y: 60 + row * 120,
		};
		setNodes([...nodes, newNode]);
	};

	const removeNode = (id: string) => {
		setNodes(nodes.filter((n) => n.id !== id));
		setEdges(edges.filter((e) => e.from !== id && e.to !== id));
		if (selectedNodeId === id) setSelectedNodeId(null);
	};

	const handlePortClick = (nodeId: string, port: "out" | "in") => {
		if (port === "out") {
			setConnectFrom(nodeId);
		} else if (connectFrom && connectFrom !== nodeId) {
			const exists = edges.some((e) => e.from === connectFrom && e.to === nodeId);
			if (!exists) {
				setEdges([...edges, { from: connectFrom, to: nodeId }]);
			}
			setConnectFrom(null);
		}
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
					{connectFrom && (
						<p className="mt-3 rounded bg-accent p-2 text-2xs text-muted-foreground">
							点击目标节点的输入端口完成连接
						</p>
					)}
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

			<div
				className="relative flex-1 overflow-auto"
				style={{
					backgroundImage: "radial-gradient(circle, var(--border) 1px, transparent 1px)",
					backgroundSize: "20px 20px",
				}}
			>
				<svg className="absolute inset-0 h-full w-full pointer-events-none" aria-label="管道连接线">
					<defs>
						<marker
							id="pipe-arrow"
							markerWidth="8"
							markerHeight="6"
							refX="8"
							refY="3"
							orient="auto"
						>
							<polygon points="0 0, 8 3, 0 6" className="fill-muted-foreground" />
						</marker>
					</defs>
					{edges.map((edge) => {
						const fromNode = nodes.find((n) => n.id === edge.from);
						const toNode = nodes.find((n) => n.id === edge.to);
						if (!fromNode || !toNode) return null;
						const x1 = fromNode.x + NODE_W;
						const y1 = fromNode.y + NODE_H / 2;
						const x2 = toNode.x;
						const y2 = toNode.y + NODE_H / 2;
						const cx = (x1 + x2) / 2;
						return (
							<path
								key={`${edge.from}-${edge.to}`}
								d={`M${x1},${y1} C${cx},${y1} ${cx},${y2} ${x2},${y2}`}
								fill="none"
								className="stroke-muted-foreground"
								strokeWidth="1.5"
								markerEnd="url(#pipe-arrow)"
							/>
						);
					})}
				</svg>

				{nodes.map((node) => {
					const tool = tools.find((t) => t.id === node.toolId);
					const isSelected = selectedNodeId === node.id;
					const isConnecting = connectFrom === node.id;
					return (
						<button
							type="button"
							key={node.id}
							className={`absolute flex h-14 flex-col justify-center rounded-lg border bg-background shadow-sm transition-shadow ${
								isSelected ? "border-primary shadow-md" : ""
							} ${isConnecting ? "border-ring ring-2 ring-ring/30" : ""}`}
							style={{ left: node.x, top: node.y, width: NODE_W }}
							onClick={(e) => {
								e.stopPropagation();
								setSelectedNodeId(node.id);
							}}
						>
							<div className="flex items-center gap-2 px-3">
								<span className="min-w-0 flex-1 truncate text-xs font-medium">{tool?.name}</span>
								<button
									type="button"
									onClick={(e) => {
										e.stopPropagation();
										removeNode(node.id);
									}}
									className="shrink-0 rounded text-muted-foreground hover:text-destructive"
								>
									<Trash2 size={11} aria-hidden="true" />
								</button>
							</div>
							{tool?.category && (
								<span className="px-3 text-2xs text-muted-foreground">{tool.category}</span>
							)}
							<button
								type="button"
								className="absolute -right-1.5 top-1/2 h-3 w-3 -translate-y-1/2 rounded-full border bg-background hover:bg-primary"
								onClick={(e) => {
									e.stopPropagation();
									handlePortClick(node.id, "out");
								}}
								aria-label="输出端口"
							/>
							<button
								type="button"
								className="absolute -left-1.5 top-1/2 h-3 w-3 -translate-y-1/2 rounded-full border bg-background hover:bg-primary"
								onClick={(e) => {
									e.stopPropagation();
									handlePortClick(node.id, "in");
								}}
								aria-label="输入端口"
							/>
						</button>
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
