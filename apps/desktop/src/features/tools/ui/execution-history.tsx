import { History } from "lucide-react";

import type { ToolExecution } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";

import type { BadgeTone } from "./kit";
import { Badge, formatMs, formatRelative } from "./kit";

export const STATUS_META: Record<ToolExecution["status"], { label: string; tone: BadgeTone }> = {
	success: { label: "成功", tone: "primary" },
	error: { label: "错误", tone: "danger" },
	cancelled: { label: "已取消", tone: "muted" },
	"timed-out": { label: "超时", tone: "muted" },
	denied: { label: "已拒绝", tone: "danger" },
};

export function ExecutionHistory() {
	const getRecentExecutions = useToolsStore((s) => s.getRecentExecutions);
	const recentExecutions = getRecentExecutions(100);

	return (
		<div className="flex flex-col gap-1 p-3">
			<h2 className="flex items-center gap-2 px-1 pb-1 text-xs font-semibold text-muted-foreground">
				<History size={13} aria-hidden="true" />
				执行历史
				<span className="font-normal tabular-nums">{recentExecutions.length}</span>
			</h2>
			{recentExecutions.length === 0 ? (
				<p className="px-1 py-4 text-center text-xs text-muted-foreground">
					暂无执行记录，执行一个工具后会显示在这里
				</p>
			) : (
				<ul className="flex flex-col">
					{recentExecutions.map((execution) => {
						const meta = STATUS_META[execution.status];
						return (
							<li
								key={execution.id}
								className="flex items-center gap-3 rounded-lg px-2 py-1.5 text-xs transition-colors hover:bg-accent"
							>
								<Badge tone={meta.tone}>{meta.label}</Badge>
								<span className="min-w-0 flex-1 truncate font-medium">{execution.toolId}</span>
								{execution.errorCode && (
									<span className="truncate font-mono text-2xs text-destructive">
										{execution.errorCode}
									</span>
								)}
								<span
									className="hidden max-w-32 truncate text-2xs text-muted-foreground md:inline"
									title={execution.sessionId}
								>
									{execution.sessionId}
								</span>
								<span className="w-14 text-right tabular-nums text-muted-foreground">
									{formatMs(execution.durationMs)}
								</span>
								<time
									dateTime={execution.timestamp}
									title={new Date(execution.timestamp).toLocaleString("zh-CN")}
									className="w-16 text-right text-2xs text-muted-foreground"
								>
									{formatRelative(execution.timestamp)}
								</time>
							</li>
						);
					})}
				</ul>
			)}
		</div>
	);
}
