import { Button } from "@minds/ui";
import { Play, Plus, Trash2, Workflow } from "lucide-react";
import { useState } from "react";

import { useConversationStore } from "../../conversation/model/conversation-store";
import { pipelineExecutor } from "../api/tools-api";
import { type NodeRunStatus, runPipeline } from "../model/pipeline-run";
import { CATEGORY_LABELS, toolCopy } from "../model/tool-display";
import { useToolsStore } from "../model/tools-store";
import { EmptyState, SlowNotice } from "./kit";

const STATUS: Record<NodeRunStatus, string> = {
	pending: "等待运行",
	running: "正在运行",
	done: "已完成",
	failed: "失败",
	skipped: "已跳过",
};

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
	running: "border-foreground",
	done: "border-muted-foreground",
	failed: "border-destructive",
	skipped: "opacity-40",
};
const PORT =
	"absolute top-1/2 h-3 w-3 -translate-y-1/2 rounded-full border bg-card transition-colors hover:bg-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring";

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

	const unavailable = nodes.some((node) => {
		const item = tools.find((tool) => tool.id === node.toolId);
		return !item || toolCopy(item).unavailable;
	});
	const run = async () => {
		if (running || unavailable || !nodes.length) return;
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
		if (!selectedTool || running) return;
		setRunMessage(null);
		setStatuses({});
		const col = nodes.length % 4;
		const row = Math.floor(nodes.length / 4);
		setNodes([
			...nodes,
			{ id: `node-${Date.now()}`, toolId: selectedTool, x: 80 + col * 200, y: 60 + row * 120 },
		]);
	};

	const removeNode = (id: string) => {
		setRunMessage(null);
		setStatuses({});
		if (connectFrom === id) setConnectFrom(null);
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
				setRunMessage(null);
				setStatuses({});
				setEdges([...edges, { from: connectFrom, to: nodeId }]);
			}
			setConnectFrom(null);
		}
	};

	return (
		<div className="flex h-full min-h-0 min-w-0 flex-1">
			<aside className="flex w-56 shrink-0 flex-col bg-sidebar">
				<div className="flex flex-col gap-2 border-b px-4 py-3">
					<div className="flex flex-col gap-0.5">
						<h2 className="text-sm font-semibold tracking-tight">连接多个工具</h2>
						<p className="text-2xs tabular-nums text-muted-foreground">
							{nodes.length} 个步骤，{edges.length} 条连线
						</p>
					</div>
					<input
						type="text"
						aria-label="组合名称（可选）"
						placeholder="组合名称（可选）"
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
						disabled={running}
						id="pipeline-tool"
						value={selectedTool}
						onChange={(e) => setSelectedTool(e.target.value)}
						className={FIELD}
					>
						<option value="">选择工具…</option>
						{tools.map((tool) => (
							<option key={tool.id} value={tool.id} disabled={toolCopy(tool).unavailable}>
								{toolCopy(tool).name}
								{toolCopy(tool).unavailable && "（暂不可用）"}
							</option>
						))}
					</select>
					<Button
						type="button"
						size="sm"
						variant="secondary"
						onClick={addNode}
						disabled={
							running || !tools.some((t) => t.id === selectedTool && !toolCopy(t).unavailable)
						}
						icon={<Plus size={14} strokeWidth={1.5} aria-hidden="true" />}
					>
						添加步骤
					</Button>
					<p className="text-xs leading-relaxed text-muted-foreground">
						首步不带输入。点击上一步右侧圆点，再点下一步左侧圆点传递结果。离开此页后组合不会保留。
					</p>
					<details className="text-xs text-muted-foreground">
						<summary>输入格式</summary>
						<p>
							单个上游结果传给 <code>input</code>，多个结果传给 <code>inputs</code>
							。请选用支持这些输入的工具。
						</p>
					</details>
					{connectFrom && (
						<p role="status" className="text-xs font-medium">
							请点击下一步左侧的圆点。
						</p>
					)}
				</div>
				<div className="flex flex-col gap-2 border-t p-3">
					{running && <SlowNotice label="工具组合还在运行，请稍候。" />}
					{unavailable && (
						<p role="alert" className="text-xs text-destructive">
							有工具不可用，请移除对应步骤。
						</p>
					)}
					{runMessage && (
						<p
							role="status"
							className={`text-2xs max-h-32 overflow-auto [overflow-wrap:anywhere] leading-relaxed ${runMessage.ok ? "text-muted-foreground" : "text-destructive"}`}
						>
							{runMessage.text}
						</p>
					)}
					<Button
						type="button"
						size="md"
						onClick={() => void run()}
						variant="primary"
						disabled={nodes.length === 0 || running || unavailable}
						icon={<Play size={14} strokeWidth={1.5} aria-hidden="true" />}
					>
						{running ? "运行中…" : "运行组合"}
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
					const status = statuses[node.id];
					const isConnecting = connectFrom === node.id;
					return (
						<div
							key={node.id}
							className={`group absolute flex rounded-lg border bg-card transition-colors ${
								isSelected ? "border-ring" : ""
							} ${isConnecting ? "ring-2 ring-ring/30" : ""} ${status ? STATUS_RING[status] : ""}`}
							style={{ left: node.x, top: node.y, width: NODE_W, height: NODE_H }}
						>
							<button
								type="button"
								aria-pressed={isSelected}
								onClick={() => setSelectedNodeId(node.id)}
								className="flex min-w-0 flex-1 flex-col justify-center rounded-lg px-3 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
							>
								<span className="truncate text-xs font-medium">
									{tool ? toolCopy(tool).name : node.toolId}
								</span>
								<span className="truncate text-2xs text-muted-foreground">
									{status ? STATUS[status] : tool ? CATEGORY_LABELS[tool.category] : "不可用"}
								</span>
							</button>
							<button
								type="button"
								disabled={running}
								aria-label="移除步骤"
								onClick={() => removeNode(node.id)}
								className="mr-2 self-center rounded p-1 text-muted-foreground opacity-0 transition-opacity hover:text-destructive focus-visible:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring group-hover:opacity-100"
							>
								<Trash2 size={14} strokeWidth={1.5} aria-hidden="true" />
							</button>
							<button
								type="button"
								className={`${PORT} -right-1.5`}
								onClick={() => handlePortClick(node.id, "out")}
								disabled={running}
								aria-label="连接到下一步"
							/>
							<button
								type="button"
								className={`${PORT} -left-1.5`}
								onClick={() => handlePortClick(node.id, "in")}
								disabled={running}
								aria-label="接收上一步的结果"
							/>
						</div>
					);
				})}

				{nodes.length === 0 && (
					<div className="flex h-full">
						<EmptyState
							icon={<Workflow size={20} strokeWidth={1.5} aria-hidden="true" />}
							title={tools.length ? "先添加一个不需要输入的工具" : "还没有工具"}
							description={
								tools.length
									? "再添加下一个工具，连接两个步骤。运行后会依次执行，遇到错误会停止。"
									: "请先在「使用工具」里查找扩展工具。"
							}
						/>
					</div>
				)}
			</div>
		</div>
	);
}
