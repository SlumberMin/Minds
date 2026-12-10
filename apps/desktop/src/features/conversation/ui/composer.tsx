import type { ImageRef } from "@minds/runtime-contract";
import { ImagePlus, Slash, Square } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { useCapability } from "../model/capability-store";
import { useComposerDraftStore } from "../model/composer-draft.store";
import { canAbort, useConversationStore } from "../model/conversation-store";
import { useSessionStats } from "../model/session-stats-store";
import {
	commandLabel,
	isCompleteCommand,
	isSlashQuery,
	rankSlashCommands,
	slashQuery,
} from "../model/slash-commands";
import { slashLabel } from "../model/slash-labels";
import { animateSendPlane } from "./send-animation";

/** The composer grows with the draft, up to this; past it the text scrolls. */
const MAX_HEIGHT = 160;

interface Attachment {
	id: number;
	file: File;
	image: ImageRef | null;
	error: string | null;
}

/** Monotonic id for an attachment; only identity matters, not the value. */
let attachmentCounter = 0;
function nextAttachmentId(): number {
	attachmentCounter += 1;
	return attachmentCounter;
}

function readAsDataUrl(file: File): Promise<string> {
	return new Promise((resolve, reject) => {
		const reader = new FileReader();
		reader.onload = () =>
			typeof reader.result === "string"
				? resolve(reader.result)
				: reject(new Error("无法读取这个文件。"));
		reader.onerror = () => reject(new Error("无法读取这个文件。"));
		reader.readAsDataURL(file);
	});
}

/**
 * The composer dock. Draft survives a failed send; attachment errors stay with
 * a retry; the box grows rather than scrolling.
 */
export function Composer({
	connecting = false,
	unavailable = false,
}: {
	connecting?: boolean;
	unavailable?: boolean;
}) {
	const [highlighted, setHighlighted] = useState(0);
	const [attachments, setAttachments] = useState<Attachment[]>([]);
	const [sent, setSent] = useState(false);
	const textareaRef = useRef<HTMLTextAreaElement | null>(null);
	const pickerRef = useRef<HTMLInputElement | null>(null);
	const planeRef = useRef<HTMLSpanElement | null>(null);

	const send = useConversationStore((state) => state.send);
	const abort = useConversationStore((state) => state.abort);
	const busy = useConversationStore((state) => canAbort(state)) || connecting;
	const slashCommands = useConversationStore((state) => state.slashCommands);
	const sessionId = useConversationStore((state) => state.sessionId);
	const draftKey = sessionId ?? "";
	const draft = useComposerDraftStore((state) => state.drafts[draftKey] ?? "");
	const writeDraft = useComposerDraftStore((state) => state.setDraft);
	const setDraft = (text: string) => writeDraft(draftKey, text);
	const turns = useConversationStore((state) => state.usage.turns);

	// A finished turn moves the context pressure, so re-read even if session id unchanged.
	const { stats } = useSessionStats(sessionId, turns);
	const context = stats?.context ?? null;
	const interrupt = useCapability("interrupt");

	// biome-ignore lint/correctness/useExhaustiveDependencies: draft is the trigger — the box has to be re-measured whenever the text changes
	useLayoutEffect(() => {
		const element = textareaRef.current;
		if (!element) return;
		element.style.height = "auto";
		element.style.height = `${Math.min(element.scrollHeight, MAX_HEIGHT)}px`;
	}, [draft]);

	// The menu is open exactly while the draft is an unfinished slash command.
	const menuOpen = isSlashQuery(draft) && slashCommands.length > 0;
	const matches = menuOpen ? rankSlashCommands(slashCommands, slashQuery(draft)) : [];

	/** Replace the typed name with a chosen command. */
	const choose = (name: string): void => {
		setDraft(`/${name} `);
		setHighlighted(0);
	};

	const attach = (files: readonly File[]): void => {
		for (const file of files) {
			const id = nextAttachmentId();
			setAttachments((current) => [...current, { id, file, image: null, error: null }]);
			void readAsDataUrl(file)
				.then((source) => {
					setAttachments((current) =>
						current.map((e) =>
							e.id === id
								? { ...e, image: { source, mimeType: file.type || null }, error: null }
								: e,
						),
					);
				})
				.catch(() => {
					setAttachments((current) =>
						current.map((e) => (e.id === id ? { ...e, error: "读取失败，可以重试。" } : e)),
					);
				});
		}
	};

	const retry = (id: number): void => {
		const entry = attachments.find((c) => c.id === id);
		if (!entry) return;
		setAttachments((cur) => cur.map((c) => (c.id === id ? { ...c, error: null } : c)));
		void readAsDataUrl(entry.file)
			.then((source) => {
				setAttachments((cur) =>
					cur.map((c) =>
						c.id === id
							? { ...c, image: { source, mimeType: entry.file.type || null }, error: null }
							: c,
					),
				);
			})
			.catch(() => {
				setAttachments((current) =>
					current.map((candidate) =>
						candidate.id === id ? { ...candidate, error: "读取失败，可以重试。" } : candidate,
					),
				);
			});
	};

	// An image with no text is a valid prompt: "look at this" needs no words.
	const ready = attachments.every((entry) => entry.image !== null);
	const canSend =
		!busy && !unavailable && ready && (draft.trim().length > 0 || attachments.length > 0);

	const submit = (): void => {
		if (!canSend) return;
		const images = attachments.flatMap((entry) => (entry.image ? [entry.image] : []));
		setDraft("");
		setAttachments([]);
		void send(draft.trim(), images);
		setSent(true);
		window.setTimeout(() => setSent(false), 1600);
		animateSendPlane(planeRef.current);
	};

	return (
		<form
			className="workbench-composer"
			onSubmit={(event) => {
				event.preventDefault();
				submit();
			}}
		>
			{attachments.length > 0 && (
				<div className="mb-1.5 flex flex-wrap gap-1.5">
					{attachments.map((entry, index) => (
						<div key={entry.id} className="relative">
							{entry.image ? (
								<img
									src={entry.image.source}
									alt={`附件 ${index + 1}`}
									className="size-12 rounded-md border border-border object-cover"
								/>
							) : (
								<div
									aria-busy={entry.error === null}
									className="flex size-12 items-center justify-center rounded-md border border-border text-2xs text-muted-foreground"
								>
									{entry.error === null ? "读取中" : "失败"}
								</div>
							)}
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
							{entry.error && (
								<p role="alert" className="mt-1 max-w-24 text-2xs text-destructive">
									{entry.error}
									<button type="button" className="ml-1 underline" onClick={() => retry(entry.id)}>
										重试
									</button>
								</p>
							)}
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
								{slashLabel(match.command.name) && (
									<span className="shrink-0 text-2xs text-foreground">
										{slashLabel(match.command.name)}
									</span>
								)}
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
				ref={textareaRef}
				value={draft}
				rows={2}
				placeholder={
					connecting || unavailable ? "可以先写下任务草稿…" : "描述你想完成的事，或输入 / 打开命令"
				}
				className="min-h-14 w-full resize-none bg-transparent px-2 py-2 text-sm outline-none placeholder:text-muted-foreground"
				onChange={(event) => {
					setDraft(event.target.value);
					setHighlighted(0);
				}}
				onPaste={(event) => {
					// Pasting a screenshot: read as data URL so nothing depends on a temp file.
					const files = [...event.clipboardData.files].filter((file) =>
						file.type.startsWith("image/"),
					);
					if (files.length === 0) return;
					event.preventDefault();
					attach(files);
				}}
				onKeyDown={(event) => {
					if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
					// The menu owns arrows + Enter while open; highlighted row is what Enter picks.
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

			<div className="flex items-center gap-2 px-1.5 pt-1">
				<input
					ref={pickerRef}
					type="file"
					accept="image/*"
					multiple
					className="hidden"
					onChange={(event) => {
						attach([...(event.target.files ?? [])]);
						event.target.value = "";
					}}
				/>
				<button
					type="button"
					aria-label="添加图片"
					title="添加图片"
					className="minds-pressable rounded-md border border-border p-1 text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={() => pickerRef.current?.click()}
				>
					<ImagePlus size={14} strokeWidth={1.5} aria-hidden="true" />
				</button>

				{slashCommands.length > 0 && (
					<button
						type="button"
						aria-label="插入命令"
						title="输入 / 使用命令"
						className="minds-pressable rounded-md border border-border p-1 text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
						onClick={() => {
							setDraft(draft.startsWith("/") ? draft : `/${draft}`);
							setHighlighted(0);
							textareaRef.current?.focus();
						}}
					>
						<Slash size={14} strokeWidth={1.5} aria-hidden="true" />
					</button>
				)}

				{context && (
					<span
						className="font-mono text-2xs text-muted-foreground"
						title={`上下文窗口已用 ${context.tokens} / ${context.contextWindow}。未发消息时也有占用：系统提示词、工具定义和项目说明会先占一部分。`}
					>
						上下文 {Math.round(context.percent)}%
						{context.percent >= 80 && <span className="ml-1 text-foreground">接近上限</span>}
					</span>
				)}

				<span className="min-w-0 flex-1" />

				{busy && interrupt.enabled && (
					<button
						type="button"
						className="minds-pressable flex items-center gap-1 rounded-md border border-border px-2.5 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
						onClick={() => void abort()}
					>
						<Square size={10} strokeWidth={2} aria-hidden="true" />
						停止
					</button>
				)}
				<button
					type="submit"
					disabled={!canSend}
					data-done={sent ? "" : undefined}
					title={ready ? undefined : "有附件还没读取完"}
					className="minds-pressable inline-flex h-9 items-center gap-1.5 rounded-lg bg-primary px-3 text-sm text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
				>
					<span ref={planeRef} className="minds-send-plane" aria-hidden="true">
						<svg viewBox="0 0 20 20" width="15" height="15" aria-hidden="true">
							<path
								d="M17.5 2.5 9 11M17.5 2.5l-5 15-3.5-6.5L2.5 7.5l15-5Z"
								fill="none"
								stroke="currentColor"
								strokeWidth="1.7"
								strokeLinecap="round"
								strokeLinejoin="round"
							/>
						</svg>
					</span>
					<span className="minds-swap">
						<span>发送</span>
						<span aria-hidden="true">已发送</span>
					</span>
				</button>
			</div>
		</form>
	);
}
