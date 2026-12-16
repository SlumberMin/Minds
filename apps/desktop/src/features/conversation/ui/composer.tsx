import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { usePermissionChange } from "../../settings/model/permission-change";
import { useCapability } from "../model/capability-store";
import { useComposerDraftStore } from "../model/composer-draft.store";
import { canAbort, useConversationStore } from "../model/conversation-store";
import { useSessionStats } from "../model/session-stats-store";
import {
	isCompleteCommand,
	isSlashQuery,
	rankSlashCommands,
	slashQuery,
} from "../model/slash-commands";
import {
	type Attachment,
	ComposerAttachments,
	nextAttachmentId,
	readAsDataUrl,
} from "./composer-attachments";
import { ComposerSlashMenu } from "./composer-slash-menu";
import { ComposerToolbar } from "./composer-toolbar";
import { animateSendPlane } from "./send-animation";

/** The composer grows with the draft, up to this; past it the text scrolls. */
const MAX_HEIGHT = 160;

const READ_FAILED = "读取失败，可以重试。";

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
	const planeRef = useRef<HTMLSpanElement | null>(null);
	const sentTimer = useRef<number | null>(null);

	useEffect(
		() => () => {
			if (sentTimer.current !== null) window.clearTimeout(sentTimer.current);
		},
		[],
	);

	const send = useConversationStore((state) => state.send);
	const abort = useConversationStore((state) => state.abort);
	const running = useConversationStore(canAbort);
	const owner = useConversationStore((state) => state.retry);
	const switching = usePermissionChange((s) => s.owner === owner);
	const busy = running || connecting || switching;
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

	const load = (id: number, file: File): void => {
		void readAsDataUrl(file)
			.then((source) => {
				setAttachments((current) =>
					current.map((e) =>
						e.id === id ? { ...e, image: { source, mimeType: file.type || null }, error: null } : e,
					),
				);
			})
			.catch(() => {
				setAttachments((current) =>
					current.map((e) => (e.id === id ? { ...e, error: READ_FAILED } : e)),
				);
			});
	};

	const attach = (files: readonly File[]): void => {
		for (const file of files) {
			const id = nextAttachmentId();
			setAttachments((current) => [...current, { id, file, image: null, error: null }]);
			load(id, file);
		}
	};

	const retry = (id: number): void => {
		const entry = attachments.find((c) => c.id === id);
		if (!entry) return;
		setAttachments((cur) => cur.map((c) => (c.id === id ? { ...c, error: null } : c)));
		load(id, entry.file);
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
		if (sentTimer.current !== null) window.clearTimeout(sentTimer.current);
		sentTimer.current = window.setTimeout(() => setSent(false), 1600);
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
			<ComposerAttachments
				attachments={attachments}
				onRetry={retry}
				onRemove={(id) => setAttachments((current) => current.filter((c) => c.id !== id))}
			/>

			{menuOpen && (
				<ComposerSlashMenu
					matches={matches}
					highlighted={highlighted}
					onHighlight={setHighlighted}
					onChoose={choose}
				/>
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
					running
						? "可以先写下一条消息，等本轮结束再发送…"
						: connecting || unavailable
							? "可以先写下任务草稿…"
							: "描述你想完成的事，或输入 / 打开命令"
				}
				className="min-h-14 w-full resize-none bg-transparent px-2 py-2 text-base leading-relaxed outline-none placeholder:text-muted-foreground"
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
						const picking =
							event.key === "Tab" ||
							(event.key === "Enter" &&
								!event.shiftKey &&
								!isCompleteCommand(draft, slashCommands));
						if (picking) {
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

			<ComposerToolbar
				onAttach={attach}
				onSlash={
					slashCommands.length > 0
						? () => {
								setDraft(draft.startsWith("/") ? draft : `/${draft}`);
								setHighlighted(0);
								textareaRef.current?.focus();
							}
						: null
				}
				context={context}
				showStop={running && interrupt.enabled}
				onStop={() => void abort()}
				canSend={canSend}
				ready={ready}
				sent={sent}
				planeRef={planeRef}
			/>
		</form>
	);
}
