import { useToolsStore } from "../model/tools-store";

export function ToolDetail() {
	const selectedToolId = useToolsStore((s) => s.selectedToolId);
	const getToolById = useToolsStore((s) => s.getToolById);

	if (!selectedToolId) {
		return (
			<div className="flex h-full items-center justify-center p-8 text-muted-foreground">
				选择一个工具查看详情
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

	return (
		<div className="flex flex-col gap-4 p-4">
			<div className="flex flex-col gap-2">
				<h2 className="text-xl font-semibold">{tool.name}</h2>
				<p className="text-sm text-muted-foreground">{tool.description}</p>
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
					{tool.executor.runtime && (
						<>
							<div className="text-muted-foreground">运行时</div>
							<div>{tool.executor.runtime}</div>
						</>
					)}
				</div>
			</div>

			<div className="flex flex-col gap-2 rounded-lg border p-4">
				<h3 className="font-medium">权限注解</h3>
				<div className="flex flex-wrap gap-2">
					{tool.annotations.readOnlyHint && (
						<span className="rounded bg-green-100 px-2 py-1 text-xs text-green-700">只读</span>
					)}
					{tool.annotations.destructiveHint && (
						<span className="rounded bg-red-100 px-2 py-1 text-xs text-red-700">破坏性</span>
					)}
					{tool.annotations.openWorldHint && (
						<span className="rounded bg-blue-100 px-2 py-1 text-xs text-blue-700">开放世界</span>
					)}
					{tool.annotations.idempotentHint && (
						<span className="rounded bg-purple-100 px-2 py-1 text-xs text-purple-700">幂等</span>
					)}
					{tool.annotations.requiresScreenCapture && (
						<span className="rounded bg-yellow-100 px-2 py-1 text-xs text-yellow-700">
							需要屏幕捕获
						</span>
					)}
					{tool.annotations.requiresInputControl && (
						<span className="rounded bg-orange-100 px-2 py-1 text-xs text-orange-700">
							需要输入控制
						</span>
					)}
					{tool.annotations.requiresAdmin && (
						<span className="rounded bg-red-100 px-2 py-1 text-xs text-red-700">需要管理员</span>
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
