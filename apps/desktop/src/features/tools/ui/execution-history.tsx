import { useToolsStore } from "../model/tools-store";

const STATUS_COLORS = {
	success: "bg-accent text-foreground",
	error: "bg-destructive/10 text-destructive",
	cancelled: "bg-muted text-muted-foreground",
	"timed-out": "bg-muted text-muted-foreground",
	denied: "bg-destructive/10 text-destructive",
};

const STATUS_LABELS = {
	success: "成功",
	error: "错误",
	cancelled: "已取消",
	"timed-out": "超时",
	denied: "已拒绝",
};

export function ExecutionHistory() {
	const getRecentExecutions = useToolsStore((s) => s.getRecentExecutions);

	const recentExecutions = getRecentExecutions(100);

	if (recentExecutions.length === 0) {
		return (
			<div className="flex h-full items-center justify-center p-8 text-muted-foreground">
				暂无执行记录
			</div>
		);
	}

	return (
		<div className="flex flex-col gap-2 p-4">
			<h2 className="text-lg font-semibold">执行历史</h2>
			<div className="flex flex-col gap-2">
				{recentExecutions.map((execution) => (
					<div key={execution.id} className="flex flex-col gap-2 rounded-lg border p-3">
						<div className="flex items-center justify-between">
							<div className="flex items-center gap-2">
								<span className="font-medium">{execution.toolId}</span>
								<span className={`rounded px-2 py-0.5 text-xs ${STATUS_COLORS[execution.status]}`}>
									{STATUS_LABELS[execution.status]}
								</span>
							</div>
							<span className="text-xs text-muted-foreground">{execution.durationMs}ms</span>
						</div>
						<div className="flex items-center gap-4 text-xs text-muted-foreground">
							<span>会话: {execution.sessionId}</span>
							<span>{new Date(execution.timestamp).toLocaleString("zh-CN")}</span>
						</div>
						{execution.errorCode && (
							<div className="text-xs text-destructive">错误码: {execution.errorCode}</div>
						)}
					</div>
				))}
			</div>
		</div>
	);
}
