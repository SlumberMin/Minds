import { memo, useMemo, useRef } from "react";
import type { ConversationMessage, ToolCallEntry } from "../model/conversation-state";
import { parseMarkdownBlocks } from "../model/markdown-blocks";
import type { StreamingMarkdownSegments } from "../model/markdown-model";
import { segmentStreamingMarkdown } from "../model/streaming-markdown";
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
		void segmentationCache;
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
			<Caret />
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
	const streaming = message.status === "streaming";

	return (
		<article className="group flex flex-col gap-1">
			<div className="text-2xs font-medium tracking-wide text-muted-foreground uppercase">
				{isUser ? "你" : message.role === "assistant" ? "助手" : "系统"}
			</div>
			<div
				className={
					isUser
						? "rounded-xl bg-accent px-3.5 py-2.5 text-sm whitespace-pre-wrap"
						: "text-sm leading-relaxed"
				}
			>
				{message.reasoning.length > 0 && (
					<details className="mb-2 text-2xs text-muted-foreground">
						<summary className="cursor-pointer select-none">思考过程</summary>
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
			{message.status === "error" && (
				<p className="text-2xs text-destructive">这条消息未能完成。</p>
			)}
		</article>
	);
});

/** Memoised for the same reason as `MessageItem`: a stream redraws the list. */
export const ToolCallItem = memo(function ToolCallItem({ call }: { call: ToolCallEntry }) {
	const running = call.phase !== "finished";
	return (
		<details className="rounded-lg border border-border bg-card/60">
			<summary className="flex cursor-pointer items-center gap-2 px-3 py-2 text-xs select-none">
				<span
					aria-hidden="true"
					className={
						running
							? "size-1.5 rounded-full border border-muted-foreground motion-safe:animate-pulse"
							: "size-1.5 rounded-full bg-muted-foreground"
					}
				/>
				<span className="font-mono">{call.tool}</span>
				<span className="text-muted-foreground">
					{running ? "运行中" : call.error ? "失败" : "完成"}
				</span>
				{call.exitCode !== null && (
					<span className="ml-auto font-mono text-2xs text-muted-foreground">
						exit {call.exitCode}
					</span>
				)}
			</summary>
			<div className="border-t border-border px-3 py-2">
				{call.output.length > 0 ? (
					<pre className="max-h-64 overflow-auto font-mono text-2xs whitespace-pre-wrap text-muted-foreground">
						{call.output}
					</pre>
				) : (
					<p className="text-2xs text-muted-foreground">没有输出。</p>
				)}
				{call.error && <p className="mt-2 text-2xs text-destructive">{call.error}</p>}
			</div>
		</details>
	);
});
