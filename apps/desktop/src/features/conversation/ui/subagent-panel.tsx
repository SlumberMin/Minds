import type { SubagentEntry } from "../model/conversation-state";

/**
 * Subagents the runtime is running.
 *
 * Shown beside the transcript, not inside it: a subagent works in its own
 * conversation, and folding its messages into this one would make them read as
 * if the main agent had said them. The panel answers "is something running
 * elsewhere, and did it finish" without pretending to be the transcript.
 */
export function SubagentPanel({ subagents }: { subagents: readonly SubagentEntry[] }) {
	if (subagents.length === 0) return null;
	const running = subagents.filter((entry) => !entry.finished).length;

	return (
		<section className="mb-3 rounded-lg border border-border px-3 py-2">
			<h2 className="text-2xs font-medium">
				子代理 · {subagents.length}
				{running > 0 && <span className="ml-2 text-muted-foreground">{running} 个运行中</span>}
			</h2>
			<ul className="mt-1 space-y-0.5">
				{subagents.map((entry) => (
					<li key={entry.id} className="flex items-baseline gap-2 text-2xs">
						<span
							aria-hidden="true"
							className="w-3 shrink-0 text-muted-foreground"
							title={entry.finished ? "已结束" : "运行中"}
						>
							{entry.finished ? "✓" : "◐"}
						</span>
						<span className="min-w-0 flex-1 truncate">{entry.title ?? entry.id}</span>
						{entry.status && <span className="shrink-0 text-muted-foreground">{entry.status}</span>}
					</li>
				))}
			</ul>
		</section>
	);
}
