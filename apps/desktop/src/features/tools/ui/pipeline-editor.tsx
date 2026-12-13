import { Button } from "@minds/ui";
import { Play, Plus, Trash2, Workflow } from "lucide-react";
import { useState } from "react";

import { useConversationStore } from "../../conversation/model/conversation-store";
import { pipelineExecutor } from "../api/tools-api";
import { type NodeRunStatus, runPipeline } from "../model/pipeline-run";
import { useToolsStore } from "../model/tools-store";

import { EmptyState } from "./kit";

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

const FIELD =
	"w-full rounded-lg border bg-card px-2.5 py-1.5 text-xs transition-colors focus-visible:border-ring focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/30";
const STATUS_RING: Record<NodeRunStatus, string> = {
	pending: "opacity-70",
	running: "border-ring ring-2 ring-ring/40 animate-pulse",
	done: "border-[var(--tint)]",
	failed: "border-destructive",
	skipped: "opacity-40",
};
const PORT =
	"absolute top-1/2 h-3 w-3 -translate-y-1/2 rounded-full border bg-card transition-colors hover:bg-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring";

export function PipelineEditor() {
	const tools = useToolsStore((s) => s.tools);
	const [nodes, setNodes] = useState<PipelineNode[]>([]);
	const [edges, setEdges] = useState<PipelineEdge[]>([]);
	const [selectedTool, setSelectedTool] = useState("");
	const [pipelineName, setPipelineName] = useState("");
	const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
	const [connectFrom, setConnectFrom] = useState<string | null>(null);
	const [statuses, setStatuses] = useState<Record<string, NodeRunStatus>>({});
	const [running, setRunning] = useState(false);
	const [runMessage, setRunMessage] = useState<{ ok: boolean; text: string } | null>(null);

	const run = async () => {
		setRunning(true);
		setRunMessage(null);
		setStatuses({});
		const result = await runPipeline(
			nodes,
			edges,
			pipelineExecutor(useConversationStore.getState().sessionId),
			(id, status) => setStatuses((prev) => ({ ...prev, [id]: status })),
		);
		setRunMessage({ ok: result.ok, text: result.message });
		setRunning(false);
		void useToolsStore.getState().refreshExecutions();
	};

	const addNode = () => {
		if (!selectedTool) return;
		const col = nodes.length % 4;
		const row = Math.floor(nodes.length / 4);
		setNodes([
			...nodes,
			{ id: `node-${Date.now()}`, toolId: selectedTool, x: 80 + col * 200, y: 60 + row * 120 },
		]);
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
			if (!exists) setEdges([...edges, { from: connectFrom, to: nodeId }]);
			setConnectFrom(null);
		}
	};

	return (
		<div className="flex h-full min-h-0 flex-1">
			<aside className="flex w-64 shrink-0 flex-col border-r">
				<div className="flex flex-col gap-2 border-b px-4 py-3">
					<div className="flex flex-col gap-0.5">
						<h2 className="text-sm font-semibold tracking-tight">管道</h2>
						<p className="text-2xs tabular-nums text-muted-foreground">
							{nodes.length} 个节点，{edges.length} 条连线
						</p>
					</div>
					<input
						type="text"
						aria-label="管道名称"
						placeholder="管道名称"
						value={pipelineName}
						onChange={(e) => setPipelineName(e.target.value)}
						className={FIELD}
					/>
				</div>
				<div className="flex flex-1 flex-col gap-2 overflow-y-auto p-4">
					<label
						htmlFor="pipeline-tool"
						className="text-2xs font-medium uppercase tracking-wide text-muted-foreground"
					>
						添加工具
					</label>
					<select
						id="pipeline-tool"
						value={selectedTool}
						onChange={(e) => setSelectedTool(e.target.value)}
						className={FIELD}
					>
						<option value="">选择工具…</option>
						{tools.map((tool) => (
							<option key={tool.id} value={tool.id}>
								{tool.name}
							</option>
						))}
					</select>
					<Button
						type="button"
						size="sm"
						variant="secondary"
						onClick={addNode}
						disabled={!selectedTool}
						icon={<Plus size={12} aria-hidden="true" />}
					>
						添加节点
					</Button>
					{connectFrom && (
						<p
							role="status"
							className="rounded-lg bg-[var(--tint-soft)] px-2.5 py-2 text-2xs text-[var(--tint)]"
						>
							点击目标节点的输入端口完成连接
						</p>
					)}
				</div>
				<div className="flex flex-col gap-2 border-t p-3">
					{runMessage && (
						<p
							role="status"
							className={`text-2xs leading-relaxed ${runMessage.ok ? "text-muted-foreground" : "text-destructive"}`}
						>
							{runMessage.text}
						</p>
					)}
					<Button
						type="button"
						size="md"
						onClick={() => void run()}
						disabled={nodes.length === 0 || running}
						icon={<Play size={12} aria-hidden="true" />}
					>
						{running ? "运行中…" : "运行管道"}
					</Button>
				</div>
			</aside>

			<div
				className="relative flex-1 overflow-auto bg-muted/40"
				style={{
					backgroundImage: "radial-gradient(circle, var(--border) 1px, transparent 1px)",
					backgroundSize: "20px 20px",
				}}
			>
				<svg className="pointer-events-none absolute inset-0 h-full w-full" aria-hidden="true">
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
						<div
							key={node.id}
							className={`group absolute flex rounded-lg border bg-card transition-colors ${
								isSelected ? "border-ring" : ""
							} ${isConnecting ? "ring-2 ring-ring/30" : ""} ${
								statuses[node.id] ? STATUS_RING[statuses[node.id] as NodeRunStatus] : ""
							}`}
							style={{ left: node.x, top: node.y, width: NODE_W, height: NODE_H }}
						>
							<button
								type="button"
								aria-pressed={isSelected}
								onClick={() => setSelectedNodeId(node.id)}
								className="flex min-w-0 flex-1 flex-col justify-center rounded-lg px-3 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
							>
								<span className="truncate text-xs font-medium">{tool?.name ?? node.toolId}</span>
								{tool?.category && (
									<span className="truncate text-2xs text-muted-foreground">{tool.category}</span>
								)}
							</button>
							<button
								type="button"
								aria-label="删除节点"
								onClick={() => removeNode(node.id)}
								className="mr-2 self-center rounded p-1 text-muted-foreground opacity-0 transition-opacity hover:text-destructive focus-visible:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring group-hover:opacity-100"
							>
								<Trash2 size={12} aria-hidden="true" />
							</button>
							<button
								type="button"
								className={`${PORT} -right-1.5`}
								onClick={() => handlePortClick(node.id, "out")}
								aria-label="输出端口"
							/>
							<button
								type="button"
								className={`${PORT} -left-1.5`}
								onClick={() => handlePortClick(node.id, "in")}
								aria-label="输入端口"
							/>
						</div>
					);
				})}

				{nodes.length === 0 && (
					<div className="flex h-full">
						<EmptyState
							icon={<Workflow size={18} aria-hidden="true" />}
							title="画布是空的"
							description="在左侧选择工具并添加节点，再从输出端口连到下一个节点的输入端口。"
						/>
					</div>
				)}
			</div>
		</div>
	);
}
