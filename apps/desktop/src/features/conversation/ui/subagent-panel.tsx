import { useState } from "react";
import type { ConversationPhase, SubagentEntry } from "../model/conversation-state";

/** What the main task is doing, in the reader's words. */
function phaseLabel(phase: ConversationPhase): string {
	switch (phase) {
		case "streaming":
			return "运行中";
		case "awaiting-input":
			return "等待你处理";
		case "opening":
			return "正在连接";
		case "failed":
			return "失败";
		default:
			return "已结束";
	}
}

interface SubagentPanelProps {
	subagents: readonly SubagentEntry[];
	/** The open conversation, which is what the subagents are working on. */
	taskTitle: string | null;
	taskPhase: ConversationPhase;
}

/**
 * The subagents of the open turn, under the task they belong to.
 *
 * Shown beside the transcript, not inside it: a subagent works in its own
 * conversation, and folding its messages into this one would make them read as
 * if the main agent had said them. Only what the runtime reports is drawn — no
 * progress bar, no percentage, no current tool — and finished agents stay
 * visible until the user folds them away, because their result may still be
 * referenced.
 */
export function SubagentPanel({ subagents, taskTitle, taskPhase }: SubagentPanelProps) {
	const [folded, setFolded] = useState(false);
	if (subagents.length === 0) return null;

	const finished = subagents.filter((entry) => entry.finished).length;
	const visible = folded ? subagents.filter((entry) => !entry.finished) : subagents;

	return (
		<section className="minds-enter mb-3 rounded-lg border border-border bg-card px-2.5 py-2">
			<div className="flex items-baseline gap-2 text-2xs">
				<span className="shrink-0 text-muted-foreground">主任务</span>
				<span className="min-w-0 flex-1 truncate font-medium">{taskTitle ?? "当前对话"}</span>
				<span className="shrink-0 text-muted-foreground">{phaseLabel(taskPhase)}</span>
			</div>

			<ul className="mt-1">
				{visible.map((entry, index) => (
					<li key={entry.id} className="flex items-baseline gap-1.5 text-2xs">
						<span aria-hidden="true" className="shrink-0 font-mono text-muted-foreground">
							{index === visible.length - 1 ? "└─" : "├─"}
						</span>
						<span
							aria-hidden="true"
							className="w-3 shrink-0 text-muted-foreground"
							title={entry.finished ? "已结束" : "运行中"}
						>
							{entry.finished ? "✓" : "◐"}
						</span>
						<span className="min-w-0 flex-1 truncate">{entry.title ?? entry.id}</span>
						<span className="shrink-0 text-muted-foreground">
							{entry.status ?? (entry.finished ? "已完成" : "运行中")}
						</span>
					</li>
				))}
			</ul>

			{finished > 0 && (
				<button
					type="button"
					className="minds-pressable mt-1 rounded-md px-1 py-0.5 text-2xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={() => setFolded((current) => !current)}
				>
					{folded ? `展开已完成的 ${finished} 个` : "收起已完成的"}
				</button>
			)}
		</section>
	);
}
