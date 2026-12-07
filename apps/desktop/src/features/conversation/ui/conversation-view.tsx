import type { ImageRef } from "@minds/runtime-contract";
import { useState } from "react";
import { currentRequest } from "../model/conversation-state";
import { canAbort, useConversationStore } from "../model/conversation-store";
import { useMessageWindow } from "../model/message-window";
import {
	commandLabel,
	isCompleteCommand,
	isSlashQuery,
	rankSlashCommands,
	slashQuery,
} from "../model/slash-commands";
import { FollowScroll } from "./follow-scroll";
import { InteractionCard } from "./interaction-card";
import { MessageItem, ToolCallItem } from "./message-item";
import { QueueIndicator } from "./queue-indicator";
import { SubagentPanel } from "./subagent-panel";

function Composer({ connecting = false }: { connecting?: boolean }) {
	const [draft, setDraft] = useState("");
	const [highlighted, setHighlighted] = useState(0);
	const send = useConversationStore((state) => state.send);
	const abort = useConversationStore((state) => state.abort);
	const busy = useConversationStore((state) => canAbort(state)) || connecting;
	const slashCommands = useConversationStore((state) => state.slashCommands);
	/**
	 * Images attached to the message being written, as data URLs.
	 *
	 * Each carries an id because two pastes of the same screenshot are two
	 * attachments: keying on content would collapse them and lose one.
	 */
	const [attachments, setAttachments] = useState<Array<{ id: number; image: ImageRef }>>([]);

	// The menu is open exactly while the draft is an unfinished slash command.
	const menuOpen = isSlashQuery(draft) && slashCommands.length > 0;
	const matches = menuOpen ? rankSlashCommands(slashCommands, slashQuery(draft)) : [];

	/** Replace the typed name with a chosen command, keeping the cursor ready for arguments. */
	const choose = (name: string): void => {
		setDraft(`/${name} `);
		setHighlighted(0);
	};

	const submit = (): void => {
		const text = draft.trim();
		// An image with no text is a valid prompt: "look at this" needs no words.
		if ((!text && attachments.length === 0) || busy) return;
		const images = attachments.map((entry) => entry.image);
		setDraft("");
		setAttachments([]);
		void send(text, images);
	};

	return (
		<form
			className="glass-float rounded-2xl p-2.5"
			onSubmit={(event) => {
				event.preventDefault();
				submit();
			}}
		>
			{attachments.length > 0 && (
				<div className="mb-1.5 flex flex-wrap gap-1.5">
					{attachments.map((entry, index) => (
						<div key={entry.id} className="relative">
							<img
								src={entry.image.source}
								alt={`附件 ${index + 1}`}
								className="size-12 rounded-md border border-border object-cover"
							/>
							<button
								type="button"
								aria-label={`移除附件 ${index + 1}`}
								className="absolute -top-1 -right-1 rounded-full border border-border bg-background px-1 text-2xs leading-none"
								onClick={() =>
									setAttachments((current) =>
										current.filter((candidate) => candidate.id !== entry.id),
									)
								}
							>
								×
							</button>
						</div>
					))}
				</div>
			)}

			{menuOpen && matches.length > 0 && (
				<div
					role="listbox"
					aria-label="可用命令"
					tabIndex={-1}
					className="mb-1.5 max-h-56 overflow-y-auto rounded-lg border border-border"
				>
					{matches.map((match, index) => (
						<div key={match.command.name}>
							<button
								type="button"
								role="option"
								aria-selected={index === highlighted}
								className={
									index === highlighted
										? "flex w-full items-baseline gap-2 bg-accent px-2.5 py-1 text-left"
										: "flex w-full items-baseline gap-2 px-2.5 py-1 text-left hover:bg-accent/60"
								}
								onMouseEnter={() => setHighlighted(index)}
								onClick={() => choose(match.command.name)}
							>
								<span className="shrink-0 font-mono text-2xs">{commandLabel(match.command)}</span>
								{match.command.description && (
									<span className="min-w-0 flex-1 truncate text-2xs text-muted-foreground">
										{match.command.description}
									</span>
								)}
							</button>
						</div>
					))}
				</div>
			)}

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
				onChange={(event) => {
					setDraft(event.target.value);
					setHighlighted(0);
				}}
				onPaste={(event) => {
					// Pasting a screenshot is the common case on a desktop; read it
					// here and keep it as a data URL, so nothing depends on a file
					// that a later save might move.
					const files = [...event.clipboardData.files].filter((file) =>
						file.type.startsWith("image/"),
					);
					if (files.length === 0) return;
					event.preventDefault();
					for (const file of files) {
						void readAsDataUrl(file).then((source) => {
							if (source) {
								setAttachments((current) => [
									...current,
									{ id: nextAttachmentId(), image: { source, mimeType: file.type || null } },
								]);
							}
						});
					}
				}}
				onKeyDown={(event) => {
					// The menu owns the arrows and Enter while it is open, so a
					// highlighted row is what Enter picks rather than sending a
					// half-typed command.
					if (menuOpen && matches.length > 0) {
						if (event.key === "ArrowDown") {
							event.preventDefault();
							setHighlighted((current) => (current + 1) % matches.length);
							return;
						}
						if (event.key === "ArrowUp") {
							event.preventDefault();
							setHighlighted((current) => (current - 1 + matches.length) % matches.length);
							return;
						}
						if (event.key === "Tab") {
							event.preventDefault();
							const picked = matches[highlighted];
							if (picked) choose(picked.command.name);
							return;
						}
						if (
							event.key === "Enter" &&
							!event.shiftKey &&
							!isCompleteCommand(draft, slashCommands)
						) {
							event.preventDefault();
							const picked = matches[highlighted];
							if (picked) choose(picked.command.name);
							return;
						}
					}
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
	const sessionId = useConversationStore((state) => state.sessionId);
	const request = useConversationStore(currentRequest);
	const answer = useConversationStore((state) => state.answer);
	const retry = useConversationStore((state) => state.retry);
	const transcript = useMessageWindow(messages, toolCalls, sessionId);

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
						{transcript.hidden > 0 && (
							<button
								type="button"
								onClick={transcript.expand}
								className="mb-2 w-full rounded-md border border-border px-3 py-1.5 text-2xs text-muted-foreground hover:bg-accent"
							>
								加载更早的记录（还有 {transcript.hidden} 条）
							</button>
						)}
						{transcript.messages.map((message) => (
							<MessageItem key={message.id} message={message} />
						))}
						{transcript.toolCalls.map((call) => (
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

/** Monotonic id for an attachment; only identity matters, not the value. */
let attachmentCounter = 0;
function nextAttachmentId(): number {
	attachmentCounter += 1;
	return attachmentCounter;
}

/** Read a pasted file as a data URL. */
function readAsDataUrl(file: File): Promise<string | null> {
	return new Promise((resolve) => {
		const reader = new FileReader();
		reader.onload = () => resolve(typeof reader.result === "string" ? reader.result : null);
		reader.onerror = () => resolve(null);
		reader.readAsDataURL(file);
	});
}
