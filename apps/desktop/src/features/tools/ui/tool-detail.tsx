import { Button } from "@minds/ui";
import {
	Braces,
	Cpu,
	Info,
	MousePointerClick,
	Play,
	RefreshCw,
	ShieldCheck,
	Timer,
} from "lucide-react";
import { useState } from "react";

import { useToolsStore } from "../model/tools-store";

import { Badge, EmptyState, formatMs, KeyValue, Page, PageHeader, Section } from "./kit";
import { CATEGORY_LABELS } from "./tool-list";

type Decision = "allow" | "ask" | "deny";

const DECISIONS: { id: Decision; label: string }[] = [
	{ id: "allow", label: "允许" },
	{ id: "ask", label: "询问" },
	{ id: "deny", label: "拒绝" },
];

function formatBytes(n: number): string {
	if (n < 1024) return `${n} B`;
	if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
	return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

function PermissionControl({
	value,
	onChange,
}: {
	value: Decision | undefined;
	onChange: (d: Decision) => void;
}) {
	return (
		<fieldset className="inline-flex rounded-lg border bg-muted p-0.5">
			<legend className="sr-only">工具权限</legend>
			{DECISIONS.map((d) => {
				const on = value === d.id;
				return (
					<button
						type="button"
						key={d.id}
						aria-pressed={on}
						onClick={() => onChange(d.id)}
						className={`rounded-md px-3 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring ${
							on
								? `bg-card ${d.id === "deny" ? "text-destructive" : "text-foreground"}`
								: "text-muted-foreground hover:text-foreground"
						}`}
					>
						{d.label}
					</button>
				);
			})}
		</fieldset>
	);
}

export function ToolDetail() {
	const selectedToolId = useToolsStore((s) => s.selectedToolId);
	const getToolById = useToolsStore((s) => s.getToolById);
	const execute = useToolsStore((s) => s.execute);
	const isExecuting = useToolsStore((s) => s.isExecuting);
	const lastResult = useToolsStore((s) => s.lastResult);
	const error = useToolsStore((s) => s.error);
	const setToolPermission = useToolsStore((s) => s.setToolPermission);
	const permissions = useToolsStore((s) => s.permissions);
	const discoverMcp = useToolsStore((s) => s.discoverMcp);

	const [argsText, setArgsText] = useState("{}");
	const [discovering, setDiscovering] = useState(false);

	if (!selectedToolId) {
		return (
			<EmptyState
				icon={<MousePointerClick size={18} aria-hidden="true" />}
				title="选择一个工具"
				description="从左侧列表选择工具查看详情、调整权限并试运行。"
				action={
					<Button
						type="button"
						size="sm"
						variant="secondary"
						disabled={discovering}
						icon={<RefreshCw size={13} aria-hidden="true" />}
						onClick={async () => {
							setDiscovering(true);
							await discoverMcp();
							setDiscovering(false);
						}}
					>
						{discovering ? "发现中…" : "发现 MCP 工具"}
					</Button>
				}
			/>
		);
	}

	const tool = getToolById(selectedToolId);
	if (!tool) {
		return (
			<EmptyState
				icon={<Info size={18} aria-hidden="true" />}
				title="工具未找到"
				description="它可能已被移除，请重新选择。"
			/>
		);
	}

	const currentPerm = permissions.find((p) => p.toolId === tool.id);

	const handleExecute = async () => {
		try {
			const parsed: unknown = JSON.parse(argsText);
			if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
				throw new Error("参数必须是 JSON 对象");
			}
			const args = parsed as Record<string, unknown>;
			await execute(tool.id, args);
		} catch (err) {
			// JSON parse error — the error state won't catch this, show inline
			useToolsStore.getState().setError(`参数格式错误：${String(err)}`);
		}
	};

	const a = tool.annotations;
	const ok = lastResult?.status === "success";

	return (
		<Page>
			<PageHeader
				title={tool.name}
				description={tool.description}
				actions={
					<Button
						type="button"
						size="md"
						icon={<Play size={13} aria-hidden="true" />}
						onClick={handleExecute}
						disabled={isExecuting}
					>
						{isExecuting ? "执行中…" : "执行"}
					</Button>
				}
			/>

			<div className="flex flex-wrap gap-1.5">
				<Badge tone="neutral">{CATEGORY_LABELS[tool.category]}</Badge>
				<Badge tone="muted">v{tool.version}</Badge>
				{a.readOnlyHint && <Badge tone="muted">只读</Badge>}
				{a.destructiveHint && <Badge tone="danger">破坏性</Badge>}
				{a.openWorldHint && <Badge tone="muted">开放世界</Badge>}
				{a.idempotentHint && <Badge tone="muted">幂等</Badge>}
				{a.requiresAdmin && <Badge tone="danger">需要管理员</Badge>}
			</div>

			<Section title="参数" icon={<Braces size={13} aria-hidden="true" />}>
				<div className="overflow-hidden rounded-lg border bg-muted focus-within:border-ring focus-within:ring-2 focus-within:ring-ring/30">
					<div className="flex items-center justify-between border-b px-3 py-1.5 text-2xs text-muted-foreground">
						<span>JSON</span>
						<span className="tabular-nums">{argsText.length} 字符</span>
					</div>
					<textarea
						aria-label="参数 JSON"
						className="block min-h-28 w-full resize-y bg-transparent p-3 font-mono text-xs leading-relaxed focus:outline-none"
						value={argsText}
						onChange={(e) => setArgsText(e.target.value)}
						spellCheck={false}
					/>
				</div>
			</Section>

			{error && (
				<p
					role="alert"
					className="rounded-lg border border-destructive/20 bg-destructive/10 px-3 py-2 text-xs text-destructive"
				>
					{error}
				</p>
			)}

			{lastResult && (
				<Section
					title="执行结果"
					icon={<Play size={13} aria-hidden="true" />}
					actions={
						<div className="flex items-center gap-2">
							<Badge tone={ok ? "primary" : "danger"}>{ok ? "成功" : lastResult.status}</Badge>
							<span className="text-2xs tabular-nums text-muted-foreground">
								{formatMs(lastResult.metadata.durationMs)}
							</span>
						</div>
					}
				>
					<pre className="max-h-60 overflow-auto rounded-lg bg-muted p-3 font-mono text-xs">
						{JSON.stringify(lastResult.content, null, 2)}
					</pre>
				</Section>
			)}

			<Section
				title="权限"
				icon={<ShieldCheck size={13} aria-hidden="true" />}
				actions={
					<span className="text-2xs text-muted-foreground">
						{currentPerm ? "已自定义" : "使用默认策略"}
					</span>
				}
			>
				<PermissionControl
					value={currentPerm?.decision}
					onChange={(d) => void setToolPermission(tool.id, d)}
				/>
			</Section>

			<div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
				<Section title="元信息" icon={<Info size={13} aria-hidden="true" />}>
					<KeyValue
						items={[
							{ label: "ID", value: <span className="font-mono">{tool.id}</span> },
							{ label: "版本", value: <span className="tabular-nums">{tool.version}</span> },
							{ label: "工具包", value: tool.packId ?? "内置" },
							{ label: "平台", value: tool.platform.join(", ") || "全平台" },
						]}
					/>
				</Section>
				<Section title="执行器" icon={<Cpu size={13} aria-hidden="true" />}>
					<KeyValue
						items={[
							{ label: "类型", value: tool.executor.type },
							...(tool.executor.function
								? [
										{
											label: "函数",
											value: <span className="font-mono">{tool.executor.function}</span>,
										},
									]
								: []),
							...(tool.executor.server ? [{ label: "服务器", value: tool.executor.server }] : []),
						]}
					/>
				</Section>
			</div>

			<Section title="执行策略" icon={<Timer size={13} aria-hidden="true" />}>
				<KeyValue
					items={[
						{
							label: "超时",
							value: <span className="tabular-nums">{formatMs(tool.execution.timeoutMs)}</span>,
						},
						{ label: "可取消", value: tool.execution.cancellable ? "是" : "否" },
						{
							label: "最大输出",
							value: (
								<span className="tabular-nums">{formatBytes(tool.execution.maxOutputBytes)}</span>
							),
						},
					]}
				/>
			</Section>
		</Page>
	);
}
