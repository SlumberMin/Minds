import { Check, ChevronRight } from "lucide-react";
import { useConversationStore } from "../model/conversation-store";
import type { TimelineItem, TimelineTurn } from "../model/timeline";
import { formatDuration, toolDuration } from "../model/tool-target";
import { turnChangedFiles, turnGoal } from "../model/turn-changes";
import { MessageItem } from "./message-item";
import { type OpenPathHandler, ToolCallItem } from "./tool-call-item";
import { TurnResultCard } from "./turn-result-card";
import { formatTokens } from "./usage-panel";

export type { OpenPathHandler };

interface TurnBlockProps {
	block: TimelineTurn;
	/** The session is still working, so an unfinished turn reads as running. */
	live: boolean;
	onOpenPath?: OpenPathHandler;
}

/**
 * One turn: what the user asked, what the agent did, and what it cost.
 *
 * The header is the anchor a reader scans for — turn number, how it ended, how
 * long it took, how much it used. Everything the runtime did not report is left
 * out; a turn whose timing was never observed shows no duration rather than a
 * zero that would read as "instant".
 */
export function TurnBlock({ block, live, onOpenPath }: TurnBlockProps) {
	const cwd = useConversationStore((state) => state.cwd);
	return (
		<section
			aria-label={block.turn ? `第 ${block.number} 回合` : undefined}
			className="flex flex-col gap-3"
			style={{
				contentVisibility: "auto",
				containIntrinsicSize: "auto 300px",
			}}
		>
			{block.turn && <TurnHeader turn={block.turn} number={block.number} live={live} />}
			{block.items.map((item) => (
				<TimelineRow key={rowKey(item)} item={item} onOpenPath={onOpenPath} />
			))}
			{block.turn?.status && (
				<TurnResultCard
					files={turnChangedFiles(block.items)}
					goal={turnGoal(block.items)}
					cwd={cwd}
					onOpenPath={onOpenPath}
				/>
			)}
		</section>
	);
}

function rowKey(item: TimelineItem): string {
	if (item.kind === "message") return `message:${item.message.id}`;
	if (item.kind === "tool") return `tool:${item.call.id}`;
	return item.id;
}

function TimelineRow({ item, onOpenPath }: { item: TimelineItem; onOpenPath?: OpenPathHandler }) {
	if (item.kind === "message") return <MessageItem message={item.message} />;
	if (item.kind === "tool") return <ToolCallItem call={item.call} onOpenPath={onOpenPath} />;
	return <ToolCallGroup group={item} onOpenPath={onOpenPath} />;
}

const STATUS_LABEL = {
	completed: "已完成",
	aborted: "已中止",
	failed: "失败",
} as const;

function TurnHeader({
	turn,
	number,
	live,
}: {
	turn: NonNullable<TimelineTurn["turn"]>;
	number: number;
	live: boolean;
}) {
	const duration = toolDuration(turn.startedAt, turn.finishedAt);
	const status = turn.status ? STATUS_LABEL[turn.status] : live ? "进行中" : null;

	return (
		<header className="flex items-center gap-2 border-b border-border/60 pb-1.5 text-2xs text-muted-foreground tabular-nums">
			<span className="font-medium text-foreground">回合 {number}</span>
			{status && (
				<span className={turn.status === "failed" ? "text-destructive" : undefined}>{status}</span>
			)}
			{duration !== null && (
				<span className="font-mono" title="由本机观测到的耗时，不是 AI 引擎上报的">
					{formatDuration(duration)}
				</span>
			)}
			{turn.usage && (
				<span
					className="font-mono"
					title={`输入 ${turn.usage.inputTokens} / 输出 ${turn.usage.outputTokens}`}
				>
					用量 {formatTokens(turn.usage.totalTokens)}
				</span>
			)}
		</header>
	);
}

/**
 * Several consecutive calls of one tool, folded into a single row.
 *
 * A turn that reads nine files should not be nine rows of the same sentence.
 * The group only ever contains finished, successful calls — a failure stays
 * visible on its own — so a collapsed group never hides something the user has
 * to see.
 */
function ToolCallGroup({
	group,
	onOpenPath,
}: {
	group: Extract<TimelineItem, { kind: "tool-group" }>;
	onOpenPath?: OpenPathHandler;
}) {
	return (
		<details className="group minds-enter rounded-lg border border-border/70 bg-card/60 transition-colors open:bg-card hover:border-border">
			<summary className="flex cursor-pointer list-none items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-2xs tabular-nums select-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none [&::-webkit-details-marker]:hidden">
				<ChevronRight
					size={12}
					strokeWidth={2}
					aria-hidden="true"
					className="shrink-0 text-muted-foreground transition-transform group-open:rotate-90"
				/>
				<Check
					size={12}
					strokeWidth={2}
					aria-hidden="true"
					className="shrink-0 text-muted-foreground"
				/>
				<span className="shrink-0 font-mono text-foreground">{group.tool}</span>
				<span className="min-w-0 flex-1 truncate text-muted-foreground">
					{group.calls.length} 次调用
				</span>
				{group.durationMs !== null && (
					<span className="shrink-0 font-mono text-muted-foreground" title="由本机观测到的耗时合计">
						{formatDuration(group.durationMs)}
					</span>
				)}
			</summary>
			<ul className="space-y-1 border-t border-border px-3 py-2">
				{group.calls.map((call) => (
					<li key={call.id}>
						<ToolCallItem call={call} onOpenPath={onOpenPath} />
					</li>
				))}
			</ul>
		</details>
	);
}
