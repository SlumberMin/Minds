import { memo, useMemo, useRef } from "react";
import { useContextMenu } from "../../../components/context-menu";
import type { ConversationMessage } from "../model/conversation-state";
import { parseMarkdownBlocks } from "../model/markdown-blocks";
import type {
	MarkdownBlock,
	StreamingBlock,
	StreamingMarkdownSegments,
} from "../model/markdown-model";
import { segmentStreamingMarkdown } from "../model/streaming-markdown";
import { CopyButton } from "./copy-button";
import { MarkdownBody } from "./markdown-block";

function Caret() {
	// The streaming caret is a shape-plus-motion signal, not a colour cue.
	return (
		<span
			aria-hidden="true"
			className="ml-0.5 inline-block h-[1em] w-px translate-y-[0.15em] bg-foreground motion-safe:animate-pulse"
		/>
	);
}

/** Per-message segmentation cache: keeps stable blocks across renders. */
const segmentationCache = new WeakMap<object, StreamingMarkdownSegments>();

/**
 * Assistant message body.
 *
 * Streaming text is split into stable blocks plus a mutable tail (see
 * `streaming-markdown.ts`). Stable blocks are parsed once and memoised; only
 * the tail is re-parsed per delta, which is what keeps long replies smooth.
 *
 * The cache is keyed on the message object, so a re-render that does not
 * change the text reuses the previous segmentation untouched.
 */
function AssistantBody({ message, active }: { message: ConversationMessage; active: boolean }) {
	const previous = useRef<StreamingMarkdownSegments | null>(null);
	const stable = useMemo(() => new WeakMap<StreamingBlock, MarkdownBlock[]>(), []);

	const segments = useMemo(() => {
		const cached = segmentationCache.get(message);
		const next = cached ?? segmentStreamingMarkdown(message.text, previous.current);
		previous.current = next;
		if (!cached) segmentationCache.set(message, next);
		return next;
	}, [message]);

	const blocks = useMemo(() => {
		const parsed = [];
		let offset = 0;
		for (const block of segments.blocks) {
			let blocks = stable.get(block);
			if (!blocks) {
				blocks = parseMarkdownBlocks(block.content, block.end - block.content.length);
				stable.set(block, blocks);
			}
			parsed.push(...blocks);
			offset = block.end;
		}
		if (segments.tail.length > 0) {
			parsed.push(...parseMarkdownBlocks(segments.tail, offset));
		}
		return parsed;
	}, [segments, stable]);

	return (
		<div className="relative">
			<MarkdownBody blocks={blocks} tail={active ? <Caret /> : undefined} />
		</div>
	);
}

/**
 * Memoised: during streaming, one token arrives per frame and the reducer
 * produces a new state object, so without this every finished message —
 * including its Markdown parse — re-renders on every token. The props are
 * immutable values from the reducer, so an identity comparison is exact.
 */
export const MessageItem = memo(function MessageItem({
	message,
	active = false,
}: {
	message: ConversationMessage;
	/** Only the live tail may draw a caret, even if older patches still say streaming. */
	active?: boolean;
}) {
	const isUser = message.role === "user";
	const isSystem = message.role === "system";
	const showReasoning = isUser || isSystem || message.status === "error";
	const label = isUser ? "你的消息" : isSystem ? "系统消息" : "助手的消息";
	const menu = useContextMenu();

	return (
		<article
			aria-label={label}
			aria-busy={active || undefined}
			className="group minds-enter flex flex-col gap-1"
			onContextMenu={(event) => {
				// Selected text keeps the WebView's own copy menu.
				if (!message.text || window.getSelection()?.toString()) return;
				menu.openAt(event, [
					{ label: "复制消息", run: () => void navigator.clipboard?.writeText(message.text) },
				]);
			}}
		>
			{menu.element}
			{isSystem && (
				<div className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">
					系统
				</div>
			)}
			<div
				className={
					isUser
						? "max-w-[85%] self-end rounded-(--radius-card) rounded-br-md bg-accent px-3.5 py-2.5 text-sm leading-relaxed break-words whitespace-pre-wrap"
						: "min-w-0 text-base leading-[1.6]"
				}
			>
				{showReasoning && message.reasoning.length > 0 && (
					<details className="mb-2 text-2xs text-muted-foreground">
						<summary className="w-fit cursor-pointer rounded-sm select-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
							查看思考过程
						</summary>
						<p className="mt-1 border-l border-border pl-2.5 whitespace-pre-wrap">
							{message.reasoning}
						</p>
					</details>
				)}
				{isUser ? message.text : <AssistantBody message={message} active={active} />}
			</div>
			{/* Hover-only, but reachable by keyboard: `focus-within` keeps it
			    available without a pointer, and it never takes layout space. */}
			{message.text && (
				<div
					className={`flex h-5 items-center gap-2 opacity-0 transition-opacity duration-(--motion-fast) group-hover:opacity-100 focus-within:opacity-100 motion-reduce:transition-none ${isUser ? "self-end" : ""}`}
				>
					<CopyButton
						text={message.text}
						label="复制"
						className="minds-pressable rounded-md px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					/>
				</div>
			)}
			{message.status === "error" && (
				<p role="alert" className="text-2xs text-destructive">
					{message.text ? "回复中断，已保留上面的内容。" : "回复中断，未收到正文。"}
				</p>
			)}
		</article>
	);
});
