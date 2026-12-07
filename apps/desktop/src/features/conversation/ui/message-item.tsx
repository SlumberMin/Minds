import type { ConversationMessage, ToolCallEntry } from "../model/conversation-state";

function Caret() {
	// The streaming caret is a shape-plus-motion signal, not a colour cue.
	return (
		<span
			aria-hidden="true"
			className="ml-0.5 inline-block h-[1em] w-px translate-y-[0.15em] bg-foreground motion-safe:animate-pulse"
		/>
	);
}

export function MessageItem({ message }: { message: ConversationMessage }) {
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
						: "text-sm leading-relaxed whitespace-pre-wrap"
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
				{message.text}
				{streaming && <Caret />}
			</div>
			{message.status === "error" && (
				<p className="text-2xs text-destructive">这条消息未能完成。</p>
			)}
		</article>
	);
}

export function ToolCallItem({ call }: { call: ToolCallEntry }) {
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
}
