import { useState } from "react";
import { currentRequest } from "../model/conversation-state";
import { canAbort, useConversationStore } from "../model/conversation-store";
import { FollowScroll } from "./follow-scroll";
import { InteractionCard } from "./interaction-card";
import { MessageItem, ToolCallItem } from "./message-item";
import { QueueIndicator } from "./queue-indicator";
import { SubagentPanel } from "./subagent-panel";

function Composer({ connecting = false }: { connecting?: boolean }) {
	const [draft, setDraft] = useState("");
	const send = useConversationStore((state) => state.send);
	const abort = useConversationStore((state) => state.abort);
	const busy = useConversationStore((state) => canAbort(state)) || connecting;

	const submit = (): void => {
		const text = draft.trim();
		if (!text || busy) return;
		setDraft("");
		void send(text);
	};

	return (
		<form
			className="glass-float rounded-2xl p-2.5"
			onSubmit={(event) => {
				event.preventDefault();
				submit();
			}}
		>
			<label className="sr-only" htmlFor="conversation-input">
				输入消息
			</label>
			<textarea
				id="conversation-input"
				value={draft}
				rows={2}
				placeholder={
					connecting
						? "正在连接 Runtime…"
						: busy
							? "正在运行，可先中止"
							: "输入消息，Enter 发送，Shift+Enter 换行"
				}
				className="w-full resize-none bg-transparent px-1.5 py-1 text-sm outline-none placeholder:text-muted-foreground"
				onChange={(event) => setDraft(event.target.value)}
				onKeyDown={(event) => {
					if (event.key === "Enter" && !event.shiftKey) {
						event.preventDefault();
						submit();
					}
				}}
			/>
			<div className="flex items-center justify-end gap-2 px-1.5 pb-0.5">
				{busy && (
					<button
						type="button"
						className="rounded-md border border-border px-2.5 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
						onClick={() => void abort()}
					>
						中止
					</button>
				)}
				<button
					type="submit"
					disabled={busy || draft.trim().length === 0}
					className="rounded-md bg-primary px-3 py-1 text-2xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
				>
					发送
				</button>
			</div>
		</form>
	);
}

/**
 * The runtime is booting.
 *
 * Shaped like a message list rather than a spinner so the layout does not jump
 * when the first real message arrives, and so the wait reads as "starting"
 * instead of "loading a page".
 */
function ConnectingState() {
	return (
		<div className="flex flex-1 flex-col items-center justify-center gap-2 py-16" aria-busy="true">
			<p className="text-sm">正在连接 Runtime…</p>
			<p className="max-w-sm text-2xs leading-relaxed text-muted-foreground">
				Oh My Pi 启动通常需要一秒左右。连接后会自动显示这个会话的历史。
			</p>
		</div>
	);
}

function EmptyState() {
	return (
		<div className="flex flex-1 flex-col items-center justify-center gap-2 py-16 text-center">
			<p className="text-sm">这个会话还没有消息。</p>
			<p className="max-w-sm text-2xs leading-relaxed text-muted-foreground">
				发出第一条消息开始对话。合成 Runtime 会流式回答、运行一次工具并请求一次审批。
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
				className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				onClick={onRetry}
			>
				重新打开
			</button>
		</div>
	);
}

export function ConversationView() {
	const messages = useConversationStore((state) => state.messages);
	const toolCalls = useConversationStore((state) => state.toolCalls);
	const notices = useConversationStore((state) => state.notices);
	const phase = useConversationStore((state) => state.phase);
	const error = useConversationStore((state) => state.error);
	const stopReason = useConversationStore((state) => state.stopReason);
	const pendingRequests = useConversationStore((state) => state.pendingRequests);
	const subagents = useConversationStore((state) => state.subagents);
	const request = useConversationStore(currentRequest);
	const answer = useConversationStore((state) => state.answer);
	const retry = useConversationStore((state) => state.retry);

	if (phase === "failed") {
		// The runtime's own diagnosis is a notice, and the failure branch replaces
		// the transcript, so it has to be surfaced here or the user sees only
		// "crashed" with no cause.
		const diagnosis = [...notices].reverse().find((notice) => notice.level === "error");
		return (
			<ErrorState
				message={
					[error ?? `Runtime 已停止（${stopReason ?? "unknown"}）。`, diagnosis?.message]
						.filter((part): part is string => Boolean(part))
						.join("\n") || "Runtime 已停止。"
				}
				onRetry={() => void retry()}
			/>
		);
	}

	// Connecting: show the shell immediately with a skeleton rather than a
	// centred spinner. The runtime takes about a second to boot, and a blank
	// pane for that second reads as "broken", not "working".
	const connecting = phase === "idle" || phase === "opening";

	// Any growth (new message, new tool call, streamed text) bumps this so the
	// scroll container can decide whether to follow.
	const revision = messages.length + toolCalls.length + (request ? 1 : 0);

	return (
		<div className="flex min-h-0 flex-1 flex-col">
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

			<SubagentPanel subagents={subagents} />

			<FollowScroll revision={revision}>
				{messages.length === 0 && toolCalls.length === 0 ? (
					// Nothing to show yet: explain the wait only while it is genuinely
					// happening. Once a transcript exists — including one painted from
					// the session file before the runtime attached — it is shown, and
					// the composer's placeholder carries the connecting state instead.
					connecting ? (
						<ConnectingState />
					) : (
						<EmptyState />
					)
				) : (
					<>
						{messages.map((message) => (
							<MessageItem key={message.id} message={message} />
						))}
						{toolCalls.map((call) => (
							<ToolCallItem key={call.id} call={call} />
						))}
					</>
				)}
			</FollowScroll>

			{request && (
				<div className="mb-3">
					<QueueIndicator requests={pendingRequests} />
					<InteractionCard key={request.requestId} request={request} onAnswer={answer} />
				</div>
			)}

			<Composer connecting={connecting} />
		</div>
	);
}
