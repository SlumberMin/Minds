import { BreathOrb } from "@minds/ui";
import { MessageSquarePlus } from "lucide-react";
import { lazy, type ReactNode, Suspense } from "react";
import { useShallow } from "zustand/react/shallow";
import { ViewBoundary } from "../../../components/view-boundary";
import { visibleMessages } from "../model/branch";
import { currentRequest } from "../model/conversation-state";
import { useConversationStore } from "../model/conversation-store";
import { useTimelineWindow } from "../model/message-window";
import { Composer } from "./composer";
import { FollowScroll } from "./follow-scroll";
import type { OpenPathHandler } from "./turn-block";

// An empty workbench has a composer but no messages to parse or render.
const TurnBlock = lazy(async () => {
	const module = await import("./turn-block");
	return { default: module.TurnBlock };
});

// The first window covers 50 rows. Only expanded histories need the virtualizer.
const VirtualizedTranscript = lazy(async () => {
	const module = await import("./virtualized-transcript");
	return { default: module.VirtualizedTranscript };
});

// Mount FollowScroll with the resolved rows so its first measurement uses
// the transcript's height. Loading history must leave the composer usable.
function Transcript({ revision, children }: { revision: number; children: ReactNode }) {
	return (
		<ViewBoundary title="对话记录加载失败。">
			<Suspense
				fallback={
					<p role="status" className="flex-1 text-sm text-muted-foreground">
						正在加载对话记录…
					</p>
				}
			>
				<FollowScroll revision={revision}>{children}</FollowScroll>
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

function EmptyState() {
	return (
		<div className="minds-enter flex flex-1 flex-col items-center justify-center gap-2 py-16 text-center">
			<span
				aria-hidden="true"
				className="mb-1 flex size-10 items-center justify-center rounded-xl bg-[var(--tint-soft)] text-primary"
			>
				<MessageSquarePlus size={18} strokeWidth={1.5} />
			</span>
			<p className="text-sm font-medium">这个会话还没有消息</p>
			<p className="max-w-sm text-2xs leading-relaxed text-muted-foreground">
				描述你想完成的事，或输入 <kbd className="rounded bg-muted px-1 font-mono">/</kbd> 打开命令。
			</p>
		</div>
	);
}

function ErrorState({ message, onRetry }: { message: string; onRetry: () => void }) {
	return (
		<div
			role="alert"
			className="flex flex-1 flex-col items-center justify-center gap-3 py-16 text-center"
		>
			<p className="text-sm">会话无法继续。</p>
			<p className="max-w-md text-2xs leading-relaxed whitespace-pre-line text-muted-foreground">
				{message}
			</p>
			<button
				type="button"
				className="minds-pressable rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				onClick={onRetry}
			>
				重新打开
			</button>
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
	const request = useConversationStore(currentRequest);
	const retry = useConversationStore((state) => state.retry);
	const transcript = useTimelineWindow(visible, toolCalls, turns, sessionId);

	const failed = phase === "failed";
	const diagnosis = failed
		? [...notices].reverse().find((notice) => notice.level === "error")
		: null;
	const failure = failed
		? [error ?? `AI 引擎已停止（${stopReason ?? "unknown"}）。`, diagnosis?.message]
				.filter(Boolean)
				.join("\n")
		: null;

	if (failed && !emptyContent) {
		// The runtime's own diagnosis is a notice, and the failure branch replaces
		// the transcript, so it has to be surfaced here or the user sees only
		// "crashed" with no cause.
		return <ErrorState message={failure ?? "AI 引擎已停止。"} onRetry={() => void retry()} />;
	}

	// Connecting: show the shell immediately with a skeleton rather than a
	// centred spinner. The runtime takes about a second to boot, and a blank
	// pane for that second reads as "broken", not "working".
	const connecting = phase === "idle" || phase === "opening";
	const live = phase === "streaming" || phase === "awaiting-input";
	const empty = visible.length === 0 && toolCalls.length === 0 && Boolean(emptyContent);
	const failureNotice = failure && (
		<div className="workbench-failure" role="alert">
			<div>
				<p className="font-semibold">会话无法继续</p>
				<p className="mt-1 whitespace-pre-line text-muted-foreground">{failure}</p>
			</div>
			<button type="button" className="workbench-retry" onClick={() => void retry()}>
				重试
			</button>
		</div>
	);

	if (empty) {
		return (
			<div className="min-h-0 flex-1 overflow-y-auto">
				<div className="workbench-home">
					{emptyContent}
					{failureNotice}
					{!readOnly && <Composer connecting={connecting} unavailable={failed} />}
				</div>
			</div>
		);
	}

	// Any growth (new message, new tool call, streamed text) bumps this so the
	// scroll container can decide whether to follow.
	const revision = visible.length + toolCalls.length + (request ? 1 : 0);

	return (
		<div className={readOnly ? "flex min-h-0 flex-1 flex-col" : "workbench-thread"}>
			{failureNotice}
			{notices.length > 0 && (
				<ul className="mb-2 space-y-1">
					{notices.map((notice) => (
						<li
							key={notice.id}
							className={
								notice.level === "error"
									? "rounded-md border border-destructive/40 px-3 py-1.5 text-2xs"
									: "rounded-md border border-border px-3 py-1.5 text-2xs text-muted-foreground"
							}
						>
							{notice.message}
						</li>
					))}
				</ul>
			)}

			<Transcript revision={revision}>
				{visible.length === 0 && toolCalls.length === 0 ? (
					// Nothing to show yet: explain the wait only while it is genuinely
					// happening. Once a transcript exists — including one painted from
					// the session file before the runtime attached — it is shown, and
					// the composer's placeholder carries the connecting state instead.
					connecting ? (
						<ConnectingState />
					) : (
						<EmptyState />
					)
				) : transcript.blocks.length > 100 ? (
					<VirtualizedTranscript
						blocks={transcript.blocks}
						live={live}
						revision={revision}
						onOpenPath={onOpenPath}
					/>
				) : (
					<>
						{transcript.hidden > 0 && (
							<button
								type="button"
								onClick={transcript.expand}
								className="minds-pressable mb-2 w-full rounded-md border border-border px-3 py-1.5 text-2xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							>
								加载更早的记录（还有 {transcript.hidden} 条）
							</button>
						)}
						{transcript.blocks.map((block, index) => (
							<TurnBlock
								// A turn has no stable id in the reducer beyond its own; the
								// block's position plus its turn id is what identifies it.
								key={block.turn?.id ?? `orphan-${index}`}
								block={block}
								live={live && index === transcript.blocks.length - 1}
								onOpenPath={onOpenPath}
							/>
						))}
						{phase === "streaming" &&
							!visible.some((m) => m.status === "streaming" && m.text.length > 0) && (
								<div className="flex items-center gap-2 px-1" role="status">
									<BreathOrb size={6} />
									<span className="text-xs text-muted-foreground">正在思考…</span>
								</div>
							)}
					</>
				)}
			</Transcript>

			{!readOnly && <Composer connecting={connecting} unavailable={failed} />}
		</div>
	);
}
