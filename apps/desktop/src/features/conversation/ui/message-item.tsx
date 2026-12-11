import { memo, useMemo, useRef } from "react";
import { useContextMenu } from "../../../components/context-menu";
import type { ConversationMessage } from "../model/conversation-state";
import { parseMarkdownBlocks } from "../model/markdown-blocks";
import type { StreamingMarkdownSegments } from "../model/markdown-model";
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
function AssistantBody({ message }: { message: ConversationMessage }) {
	const previous = useRef<StreamingMarkdownSegments | null>(null);

	const segments = useMemo(() => {
		const cached = segmentationCache.get(message);
		if (cached) return cached;
		const next = segmentStreamingMarkdown(message.text, previous.current);
		previous.current = next;
		segmentationCache.set(message, next);
		return next;
	}, [message]);

	const blocks = useMemo(() => {
		const parsed = [];
		let offset = 0;
		for (const block of segments.blocks) {
			const start = block.end - block.content.length;
			parsed.push(...parseMarkdownBlocks(block.content, start));
			offset = block.end;
		}
		if (segments.tail.length > 0) {
			parsed.push(...parseMarkdownBlocks(segments.tail, offset));
		}
		return parsed;
	}, [segments]);

	return (
		<div className="relative">
			<MarkdownBody blocks={blocks} />
			{/* Only while this message is still arriving: a caret on finished text
			    reads as "still working" for a reply that is already done. */}
			{message.status === "streaming" && <Caret />}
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
}: {
	message: ConversationMessage;
}) {
	const isUser = message.role === "user";
	const isSystem = message.role === "system";
	const streaming = message.status === "streaming";
	const label = isUser ? "你的消息" : isSystem ? "系统消息" : "助手的消息";
	const menu = useContextMenu();

	return (
		<article
			aria-label={label}
			className="group minds-enter flex flex-col gap-1"
			onContextMenu={(event) => {
				// Selected text keeps the WebView's own copy menu.
				if (window.getSelection()?.toString()) return;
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
				{message.reasoning.length > 0 && (
					<details className="mb-2 text-2xs text-muted-foreground">
						<summary className="w-fit cursor-pointer rounded-sm select-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
							查看思考过程
						</summary>
						<p className="mt-1 border-l border-border pl-2.5 whitespace-pre-wrap">
							{message.reasoning}
						</p>
					</details>
				)}
				{isUser ? (
					<>
						{message.text}
						{streaming && <Caret />}
					</>
				) : (
					<AssistantBody message={message} />
				)}
			</div>
			{/* Hover-only, but reachable by keyboard: `focus-within` keeps it
			    available without a pointer, and it never takes layout space. */}
			<div
				className={`flex h-5 items-center gap-2 opacity-0 transition-opacity duration-(--motion-fast) group-hover:opacity-100 focus-within:opacity-100 motion-reduce:transition-none ${isUser ? "self-end" : ""}`}
			>
				<CopyButton
					text={message.text}
					label="复制"
					className="minds-pressable rounded-md px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				/>
			</div>
			{message.status === "error" && (
				<p role="alert" className="text-2xs text-destructive">
					这条消息未能完成，上面的内容是它已经写出的部分。
				</p>
			)}
		</article>
	);
});
