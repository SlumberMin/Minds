import { ChevronRight } from "lucide-react";
import { Fragment } from "react";
import { useConversationStore } from "../model/conversation-store";
import type { TimelineTurn } from "../model/timeline";
import { formatDuration, toolDuration } from "../model/tool-target";
import { type TurnPhase, turnActivity } from "../model/turn-activity";
import { turnChangedFiles, turnGoal } from "../model/turn-changes";
import { MessageItem } from "./message-item";
import { type OpenPathHandler, ToolCallItem } from "./tool-call-item";
import { useDisclosure } from "./transcript-disclosure";
import { TurnResultCard } from "./turn-result-card";
import { formatTokens } from "./usage-panel";

export type { OpenPathHandler };

interface TurnBlockProps {
	block: TimelineTurn;
	phase: TurnPhase;
	onOpenPath?: OpenPathHandler;
}

/** Keep the original order when expanded, including errors and requests that
 * remain visible in the compact view. Hidden rows don't mount Markdown or JSON. */
export function TurnBlock({ block, phase, onOpenPath }: TurnBlockProps) {
	const cwd = useConversationStore((state) => state.cwd);
	const [expanded, toggle] = useDisclosure(`turn:${block.key}`);
	const active = block.turn?.status ? null : phase;
	const { rows, first, summary, current, caretId } = turnActivity(block.items, active);

	return (
		<section
			aria-label={block.turn ? `第 ${block.number} 回合` : undefined}
			className="flex min-w-0 flex-col gap-2"
		>
			{block.turn && <TurnHeader turn={block.turn} number={block.number} />}
			{rows.map((row, index) => {
				if (row.folded && !expanded && index !== first) return null;
				const id = row.kind === "tool" ? row.call.id : row.message.id;
				return (
					<Fragment key={`${row.kind}:${id}`}>
						{index === first && (
							<ActivitySummary
								summary={summary}
								current={current}
								expanded={expanded}
								toggle={toggle}
							/>
						)}
						{(!row.folded || expanded) &&
							(row.kind === "tool" ? (
								<ToolCallItem call={row.call} live={phase !== null} onOpenPath={onOpenPath} />
							) : row.kind === "reasoning" ? (
								<p className="max-h-60 overflow-auto py-1 pl-5 text-xs leading-relaxed whitespace-pre-wrap text-muted-foreground [overflow-wrap:anywhere]">
									<span className="mr-2 font-medium">思考</span>
									{row.message.reasoning}
								</p>
							) : (
								<MessageItem message={row.message} active={row.message.id === caretId} />
							))}
					</Fragment>
				);
			})}
			{first === -1 && current && (
				<p role="status" className="text-xs text-muted-foreground">
					{current}
				</p>
			)}
			{!active && (
				<TurnResultCard
					turnKey={block.key}
					files={turnChangedFiles(block.items)}
					goal={turnGoal(block.items)}
					cwd={cwd}
					onOpenPath={onOpenPath}
				/>
			)}
		</section>
	);
}

function ActivitySummary({
	summary,
	current,
	expanded,
	toggle,
}: {
	summary: string | null;
	current: string | null;
	expanded: boolean;
	toggle: () => void;
}) {
	return (
		<button
			type="button"
			aria-expanded={expanded}
			aria-label={`${expanded ? "收起" : "展开"}活动详情，${[summary, current].filter(Boolean).join("，")}`}
			onClick={toggle}
			className="group flex min-h-8 max-w-full min-w-0 cursor-pointer items-center gap-1.5 self-start rounded-md px-1 py-1 text-left text-xs text-muted-foreground tabular-nums hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none active:bg-muted"
		>
			<ChevronRight
				size={14}
				strokeWidth={1.5}
				aria-hidden="true"
				className="shrink-0 transition-transform duration-(--motion-fast) group-aria-expanded:rotate-90 motion-reduce:transition-none"
			/>
			<span className="min-w-0">
				{current && (
					<span role="status" className="block truncate text-foreground" title={current}>
						{current}
					</span>
				)}
				{summary && (
					<span className="block truncate" title={summary}>
						{summary}
					</span>
				)}
			</span>
		</button>
	);
}

const STATUS_LABEL = {
	completed: "已完成",
	aborted: "已中止",
	failed: "失败",
} as const;

function TurnHeader({ turn, number }: { turn: NonNullable<TimelineTurn["turn"]>; number: number }) {
	const duration = toolDuration(turn.startedAt, turn.finishedAt);
	return (
		<header className="flex flex-wrap items-center gap-2 text-2xs text-muted-foreground tabular-nums">
			<span>回合 {number}</span>
			{turn.status && (
				<span className={turn.status === "failed" ? "text-destructive" : undefined}>
					{STATUS_LABEL[turn.status]}
				</span>
			)}
			{duration !== null && <span title="本机记录的耗时">{formatDuration(duration)}</span>}
			{turn.usage && (
				<span
					title={`输入 ${turn.usage.inputTokens} / 输出 ${turn.usage.outputTokens} / 缓存读取 ${turn.usage.cacheReadTokens ?? "未知"}`}
				>
					用量 {formatTokens(turn.usage.totalTokens)}
				</span>
			)}
		</header>
	);
}
