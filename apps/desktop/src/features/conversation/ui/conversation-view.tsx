import { ChevronRight, MessageSquarePlus } from "lucide-react";
import { lazy, type ReactNode, Suspense, useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { ViewBoundary } from "../../../components/view-boundary";
import { visibleMessages } from "../model/branch";
import type { NoticeEntry } from "../model/conversation-state";
import { useConversationStore } from "../model/conversation-store";
import { MESSAGE_WINDOW_STEP, useTimelineWindow } from "../model/message-window";
import { Composer } from "./composer";
import { FollowScroll } from "./follow-scroll";
import { DisclosureHistory } from "./transcript-disclosure";
import type { OpenPathHandler } from "./turn-block";

// An empty workbench has a composer but no messages to parse or render.
const TurnBlock = lazy(async () => {
	const module = await import("./turn-block");
	return { default: module.TurnBlock };
});

// Only histories longer than a page need the virtualizer.
const VirtualizedTranscript = lazy(async () => {
	const module = await import("./virtualized-transcript");
	return { default: module.VirtualizedTranscript };
});

// Mount FollowScroll with the resolved rows so its first measurement uses
// the transcript's height. Loading history must leave the composer usable.
function Transcript({ children }: { children: ReactNode }) {
	const history = useMemo(() => new Set<string>(), []);
	return (
		<ViewBoundary title="对话记录加载失败。">
			<Suspense
				fallback={
					<p role="status" className="flex-1 text-sm text-muted-foreground">
						正在加载对话记录…
					</p>
				}
			>
				<DisclosureHistory.Provider value={history}>
					<FollowScroll>{children}</FollowScroll>
				</DisclosureHistory.Provider>
			</Suspense>
		</ViewBoundary>
	);
}

/**
 * The runtime is booting.
 *
 * Shaped like a message list rather than a spinner so the layout does not jump
 * when the first real message arrives, and so the wait reads as "starting"
 * instead of "loading a page".
 */
const SKELETON_ROWS = [
	{ id: "user", own: true, lines: ["w-40"] },
	{ id: "reply", own: false, lines: ["w-full", "w-11/12", "w-2/3"] },
	{ id: "follow", own: true, lines: ["w-56"] },
] as const;

function ConnectingState() {
	return (
		<div className="minds-enter flex flex-1 flex-col gap-5 py-6" aria-busy="true">
			<p role="status" className="sr-only">
				正在连接 AI 引擎…
			</p>
			{SKELETON_ROWS.map((row) => (
				<div
					key={row.id}
					aria-hidden="true"
					className={row.own ? "flex flex-col items-end gap-1.5" : "flex flex-col gap-1.5"}
				>
					{row.lines.map((width) => (
						<span key={width} className={`minds-skeleton h-3 rounded-full ${width}`} />
					))}
				</div>
			))}
			<p className="mt-2 text-center text-2xs leading-relaxed text-muted-foreground">
				正在连接 AI 引擎，通常需要一秒左右。连接后会自动显示这个会话的历史。
			</p>
		</div>
	);
}

function EmptyState({ readOnly }: { readOnly: boolean }) {
	return (
		<div className="minds-enter flex flex-1 flex-col items-center justify-center gap-2 py-16 text-center">
			<span
				aria-hidden="true"
				className="mb-1 flex size-10 items-center justify-center rounded-xl bg-muted text-muted-foreground"
			>
				<MessageSquarePlus size={20} strokeWidth={1.5} />
			</span>
			<p className="text-sm font-medium">这个会话还没有消息</p>
			<p className="max-w-sm text-2xs leading-relaxed text-muted-foreground">
				{readOnly
					? "在对话中发送消息后，可以在这里查看记录。"
					: "描述你想完成的事，或输入 / 打开命令。"}
			</p>
		</div>
	);
}

const STOP_MESSAGES = {
	shutdown: "AI 引擎已关闭。",
	crashed: "AI 引擎意外退出。",
	restarted: "AI 引擎已重新启动，当前对话已中断。",
};

function Notices({ notices }: { notices: readonly NoticeEntry[] }) {
	const [expanded, setExpanded] = useState(false);
	const priority =
		notices.findLast((notice) => notice.level === "error") ??
		notices.findLast((notice) => notice.level === "warning") ??
		notices.at(-1);
	if (!priority) return null;
	const preview = (
		<span
			role={priority.level === "error" ? "alert" : undefined}
			className={priority.level === "error" ? "text-destructive" : "text-muted-foreground"}
		>
			{priority.message}
		</span>
	);
	if (notices.length === 1) return <p className="px-1 text-xs">{preview}</p>;
	return (
		<div className="text-xs">
			<button
				type="button"
				aria-expanded={expanded}
				onClick={() => setExpanded(!expanded)}
				className="group flex w-full min-w-0 cursor-pointer items-center gap-1.5 rounded-md p-1 text-left hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset focus-visible:outline-none active:bg-muted"
			>
				<ChevronRight
					size={14}
					strokeWidth={1.5}
					aria-hidden="true"
					className="shrink-0 group-aria-expanded:rotate-90"
				/>
				<span className="shrink-0 tabular-nums">{notices.length} 条通知</span>
				<span className={expanded ? "" : "line-clamp-1"}>{preview}</span>
			</button>
			{expanded && (
				<ul className="space-y-1 py-1 pl-6">
					{notices.map(
						(notice) =>
							notice !== priority && (
								<li
									key={notice.id}
									className={
										notice.level === "error" ? "text-destructive" : "text-muted-foreground"
									}
								>
									{notice.message}
								</li>
							),
					)}
				</ul>
			)}
		</div>
	);
}

/**
 * The transcript and the composer.
 *
 * Approval and question cards live in the context panel, which opens by itself
 * when something is pending; the transcript only follows the conversation.
 *
 * `readOnly` drops the composer: the workspace view shows the same transcript
 * beside the artefacts it produced, and one place to type is enough — a second
 * composer would compete with the first for the same draft.
 */
export function ConversationView({
	onOpenPath,
	readOnly = false,
	emptyContent,
}: {
	onOpenPath?: OpenPathHandler;
	readOnly?: boolean;
	emptyContent?: ReactNode;
}) {
	// visibleMessages builds a new array on every call; useShallow keeps the
	// snapshot stable so useSyncExternalStore doesn't loop forever.
	const visible = useConversationStore(useShallow(visibleMessages));
	const toolCalls = useConversationStore((state) => state.toolCalls);
	const turns = useConversationStore((state) => state.turns);
	const notices = useConversationStore((state) => state.notices);
	const phase = useConversationStore((state) => state.phase);
	const error = useConversationStore((state) => state.error);
	const stopReason = useConversationStore((state) => state.stopReason);
	const sessionId = useConversationStore((state) => state.sessionId);
	const retry = useConversationStore((state) => state.retry);
	const send = useConversationStore((state) => state.send);
	const lastTurnStatus = useConversationStore((state) => state.lastTurnStatus);
	const transcript = useTimelineWindow(visible, toolCalls, turns, sessionId);

	const sessionNotice = useConversationStore((state) => state.sessionNotice);
	const failed = phase === "failed";
	const detail = error?.trim();
	const stopped = stopReason ? STOP_MESSAGES[stopReason] : "与 AI 引擎的连接已中断。";
	const failure = detail && detail !== "unknown" ? detail : stopped;

	// Connecting: show the shell immediately with a skeleton rather than a
	// centred spinner. The runtime takes about a second to boot, and a blank
	// pane for that second reads as "broken", not "working".
	const connecting = phase === "idle" || phase === "opening";
	const live = phase === "streaming" || phase === "awaiting-input" ? phase : null;
	const empty = visible.length === 0 && toolCalls.length === 0;
	const failureNotice = failed && (
		<div className="workbench-failure" role="alert">
			<div>
				<p className="font-medium">会话无法继续</p>
				<p className="mt-1 whitespace-pre-line text-muted-foreground">{failure}</p>
			</div>
			<button type="button" className="workbench-retry" onClick={() => void retry()}>
				重试
			</button>
		</div>
	);

	const lastPrompt = useConversationStore((state) => state.lastPrompt);
	const denied = useConversationStore((state) => state.modelAccessDenied);
	const canResend =
		!readOnly &&
		!failed &&
		lastTurnStatus === "failed" &&
		(phase === "settled" || phase === "ready") &&
		lastPrompt !== null &&
		!denied;
	const feedback = (sessionNotice || failed || notices.length > 0 || canResend) && (
		<div
			key={`feedback:${sessionId}`}
			className="max-h-32 shrink-0 space-y-1 overflow-y-auto overscroll-contain [overflow-wrap:anywhere]"
		>
			{sessionNotice && (
				<p role="status" className="px-1 py-1 text-xs text-muted-foreground">
					{sessionNotice}
				</p>
			)}
			{failureNotice}
			<Notices notices={notices} />
			{canResend && lastPrompt && (
				<div className="flex items-center gap-2 px-1 py-0.5">
					<span className="text-2xs text-muted-foreground">上一轮失败，可重新发送。</span>
					<button
						type="button"
						className="workbench-retry"
						onClick={() => void send(lastPrompt.text, lastPrompt.images)}
					>
						重新发送上一条消息
					</button>
				</div>
			)}
		</div>
	);

	if (!sessionId && phase === "idle" && sessionNotice) {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-2 text-sm">
				{feedback}
				<p className="text-muted-foreground">新建任务或从侧栏选择一个对话。</p>
			</div>
		);
	}

	if (empty && emptyContent) {
		return (
			<div className="min-h-0 flex-1 overflow-y-auto">
				<div className="workbench-home">
					{emptyContent}
					{feedback}
					{!readOnly && <Composer key={sessionId} connecting={connecting} unavailable={failed} />}
				</div>
			</div>
		);
	}

	return (
		<div className={readOnly ? "flex min-h-0 flex-1 flex-col" : "workbench-thread"}>
			{feedback}
			<Transcript key={sessionId}>
				{empty ? (
					// Nothing to show yet: explain the wait only while it is genuinely
					// happening. Once a transcript exists — including one painted from
					// the session file before the runtime attached — it is shown, and
					// the composer's placeholder carries the connecting state instead.
					connecting ? (
						<ConnectingState />
					) : failed ? null : (
						<EmptyState readOnly={readOnly} />
					)
				) : transcript.blocks.length + transcript.hidden > MESSAGE_WINDOW_STEP ? (
					<VirtualizedTranscript {...transcript} phase={live} onOpenPath={onOpenPath} />
				) : (
					<div className="space-y-5 pb-16">
						{transcript.blocks.map((block, index) => (
							<TurnBlock
								key={block.key}
								block={block}
								phase={index === transcript.blocks.length - 1 ? live : null}
								onOpenPath={onOpenPath}
							/>
						))}
					</div>
				)}
			</Transcript>

			{!readOnly && <Composer key={sessionId} connecting={connecting} unavailable={failed} />}
		</div>
	);
}
