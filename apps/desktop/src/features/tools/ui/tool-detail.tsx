import { Button } from "@minds/ui";
import { Play, RefreshCw } from "lucide-react";
import { useState } from "react";

import { useToolsStore } from "../model/tools-store";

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
			<div className="flex h-full flex-col items-center justify-center gap-4 p-8 text-muted-foreground">
				<span>选择一个工具查看详情</span>
				<Button
					type="button"
					size="lg"
					variant="ghost"
					icon={<RefreshCw size={14} aria-hidden="true" />}
					onClick={async () => {
						setDiscovering(true);
						await discoverMcp();
						setDiscovering(false);
					}}
				>
					{discovering ? "发现中…" : "发现 MCP 工具"}
				</Button>
			</div>
		);
	}

	const tool = getToolById(selectedToolId);
	if (!tool) {
		return (
			<div className="flex h-full items-center justify-center p-8 text-muted-foreground">
				工具未找到
			</div>
		);
	}

	const currentPerm = permissions.find((p) => p.toolId === tool.id);

	const handleExecute = async () => {
		try {
			const args = JSON.parse(argsText) as Record<string, unknown>;
			await execute(tool.id, args);
		} catch (err) {
			// JSON parse error — the error state won't catch this, show inline
			useToolsStore.getState().setError(`参数格式错误：${String(err)}`);
		}
	};

	return (
		<div className="flex flex-col gap-4 p-4">
			<div className="flex items-start justify-between gap-4">
				<div className="flex flex-col gap-1">
					<h2 className="text-xl font-semibold">{tool.name}</h2>
					<p className="text-sm text-muted-foreground">{tool.description}</p>
				</div>
				<Button
					type="button"
					size="lg"
					icon={<Play size={13} aria-hidden="true" />}
					onClick={handleExecute}
					disabled={isExecuting}
				>
					{isExecuting ? "执行中…" : "执行"}
				</Button>
			</div>

			<div className="flex flex-col gap-2 rounded-lg border p-4">
				<h3 className="font-medium">参数（JSON）</h3>
				<textarea
					className="min-h-24 w-full rounded border bg-background p-2 font-mono text-xs"
					value={argsText}
					onChange={(e) => setArgsText(e.target.value)}
					spellCheck={false}
				/>
			</div>

			{lastResult && (
				<div className="flex flex-col gap-2 rounded-lg border p-4">
					<h3 className="font-medium">执行结果</h3>
					<div className="flex items-center gap-2 text-sm">
						<span
							className={lastResult.status === "success" ? "text-foreground" : "text-destructive"}
						>
							{lastResult.status}
						</span>
						<span className="text-muted-foreground">{lastResult.metadata.durationMs}ms</span>
					</div>
					<pre className="max-h-40 overflow-auto rounded bg-accent p-2 text-xs">
						{JSON.stringify(lastResult.content, null, 2)}
					</pre>
				</div>
			)}

			{error && <p className="rounded bg-destructive/10 p-3 text-sm text-destructive">{error}</p>}

			<div className="flex flex-col gap-2 rounded-lg border p-4">
				<h3 className="font-medium">权限控制</h3>
				<div className="flex items-center gap-2">
					{currentPerm ? (
						<span className="text-sm text-muted-foreground">当前：{currentPerm.decision}</span>
					) : (
						<span className="text-sm text-muted-foreground">当前：默认</span>
					)}
					<div className="flex gap-1">
						{(["allow", "ask", "deny"] as const).map((d) => (
							<Button
								key={d}
								type="button"
								size="lg"
								variant={currentPerm?.decision === d ? "primary" : "ghost"}
								onClick={() => setToolPermission(tool.id, d)}
							>
								{d === "allow" ? "允许" : d === "ask" ? "询问" : "拒绝"}
							</Button>
						))}
					</div>
				</div>
			</div>

			<div className="flex flex-col gap-2 rounded-lg border p-4">
				<h3 className="font-medium">元信息</h3>
				<div className="grid grid-cols-2 gap-2 text-sm">
					<div className="text-muted-foreground">ID</div>
					<div>{tool.id}</div>
					<div className="text-muted-foreground">版本</div>
					<div>{tool.version}</div>
					<div className="text-muted-foreground">分类</div>
					<div>{tool.category}</div>
					{tool.packId && (
						<>
							<div className="text-muted-foreground">工具包</div>
							<div>{tool.packId}</div>
						</>
					)}
					<div className="text-muted-foreground">平台</div>
					<div>{tool.platform.join(", ") || "全平台"}</div>
				</div>
			</div>

			<div className="flex flex-col gap-2 rounded-lg border p-4">
				<h3 className="font-medium">执行器</h3>
				<div className="grid grid-cols-2 gap-2 text-sm">
					<div className="text-muted-foreground">类型</div>
					<div>{tool.executor.type}</div>
					{tool.executor.function && (
						<>
							<div className="text-muted-foreground">函数</div>
							<div className="font-mono text-xs">{tool.executor.function}</div>
						</>
					)}
					{tool.executor.server && (
						<>
							<div className="text-muted-foreground">服务器</div>
							<div>{tool.executor.server}</div>
						</>
					)}
				</div>
			</div>

			<div className="flex flex-col gap-2 rounded-lg border p-4">
				<h3 className="font-medium">权限注解</h3>
				<div className="flex flex-wrap gap-2">
					{tool.annotations.readOnlyHint && (
						<span className="rounded bg-accent px-2 py-1 text-xs text-foreground">只读</span>
					)}
					{tool.annotations.destructiveHint && (
						<span className="rounded bg-destructive/10 px-2 py-1 text-xs text-destructive">
							破坏性
						</span>
					)}
					{tool.annotations.openWorldHint && (
						<span className="rounded bg-accent px-2 py-1 text-xs text-muted-foreground">
							开放世界
						</span>
					)}
					{tool.annotations.requiresAdmin && (
						<span className="rounded bg-destructive/10 px-2 py-1 text-xs text-destructive">
							需要管理员
						</span>
					)}
				</div>
			</div>

			<div className="flex flex-col gap-2 rounded-lg border p-4">
				<h3 className="font-medium">执行策略</h3>
				<div className="grid grid-cols-2 gap-2 text-sm">
					<div className="text-muted-foreground">超时</div>
					<div>{tool.execution.timeoutMs}ms</div>
					<div className="text-muted-foreground">可取消</div>
					<div>{tool.execution.cancellable ? "是" : "否"}</div>
					<div className="text-muted-foreground">最大输出</div>
					<div>{tool.execution.maxOutputBytes} 字节</div>
				</div>
			</div>
		</div>
	);
}
