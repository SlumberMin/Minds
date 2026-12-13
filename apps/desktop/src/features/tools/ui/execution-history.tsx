import { Button } from "@minds/ui";
import { History } from "lucide-react";
import { useMemo, useState } from "react";
import { toolCopy } from "../model/tool-display";
import type { ToolExecution } from "../model/tools-store";
import { useToolsStore } from "../model/tools-store";
import { Badge, type BadgeTone, EmptyState, formatMs, KeyValue, Page, PageHeader } from "./kit";

export const STATUS_META: Record<ToolExecution["status"], { label: string; tone: BadgeTone }> = {
	success: { label: "成功", tone: "neutral" },
	error: { label: "失败", tone: "danger" },
	cancelled: { label: "已取消", tone: "muted" },
	"timed-out": { label: "超时", tone: "danger" },
	denied: { label: "已拒绝", tone: "muted" },
};

export function ExecutionHistory({ onSelect }: { onSelect?: () => void } = {}) {
	const { tools, executions, selectTool } = useToolsStore();
	const [status, setStatus] = useState("");
	const names = useMemo(() => new Map(tools.map((t) => [t.id, toolCopy(t).name])), [tools]);
	const recent = executions.slice(0, 100);
	const filtered = recent.filter((e) => !status || e.status === status);
	if (!recent.length)
		return (
			<EmptyState
				icon={<History size={20} strokeWidth={1.5} aria-hidden="true" />}
				title="还没有工具使用记录"
				description="运行一次工具后，可在这里查看结果状态和耗时。"
				action={
					onSelect && (
						<Button variant="primary" onClick={onSelect}>
							去使用工具
						</Button>
					)
				}
			/>
		);

	return (
		<Page>
			<PageHeader
				title="最近使用的工具"
				description={`共读取 ${recent.length} 条，最多显示最近 100 条。记录只保留运行信息。`}
				actions={
					<select
						className="tools-field"
						value={status}
						aria-label="筛选工具运行结果"
						onChange={(e) => setStatus(e.target.value)}
					>
						<option value="">全部结果</option>
						{Object.entries(STATUS_META).map(([key, meta]) => (
							<option key={key} value={key}>
								{meta.label}
							</option>
						))}
					</select>
				}
			/>
			{!filtered.length && (
				<EmptyState
					title="没有符合条件的使用记录"
					description="换个结果类型，或查看所有记录。"
					action={<Button onClick={() => setStatus("")}>清除筛选</Button>}
				/>
			)}
			<ul>
				{filtered.map((execution) => {
					const meta = STATUS_META[execution.status];
					const name = names.get(execution.toolId);
					return (
						<li key={execution.id} className="border-b">
							<details className="text-xs">
								<summary className="py-3">
									<span className="inline-flex w-[calc(100%-1.5rem)] flex-wrap items-center gap-x-4 gap-y-1 align-middle tabular-nums">
										<Badge tone={meta.tone}>{meta.label}</Badge>
										<span className="min-w-24 flex-1 truncate font-medium text-sm">
											{name ?? execution.toolId}
										</span>
										<span className="text-muted-foreground">{formatMs(execution.durationMs)}</span>
										<time className="text-muted-foreground" dateTime={execution.timestamp}>
											{new Date(execution.timestamp).toLocaleString("zh-CN")}
										</time>
									</span>
								</summary>
								<div className="flex flex-col items-start gap-3 pb-4 pl-4">
									<KeyValue
										items={[
											{ label: "工具标识", value: execution.toolId },
											{
												label: "对话编号",
												value:
													execution.sessionId === "manual"
														? "手动运行，未关联对话"
														: execution.sessionId || "未知",
											},
											{ label: "记录编号", value: execution.id },
											...(execution.errorCode
												? [{ label: "错误代码", value: execution.errorCode }]
												: []),
										]}
									/>
									{name && onSelect && (
										<Button
											onClick={() => {
												selectTool(execution.toolId);
												onSelect();
											}}
										>
											查看这个工具
										</Button>
									)}
								</div>
							</details>
						</li>
					);
				})}
			</ul>
		</Page>
	);
}
