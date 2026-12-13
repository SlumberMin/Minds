import { ImagePlus, Slash, Square } from "lucide-react";
import { type RefObject, useRef } from "react";

const ICON_BUTTON =
	"minds-pressable flex size-7 items-center justify-center rounded-full text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none";

export interface ContextUsage {
	tokens: number;
	contextWindow: number;
	percent: number;
}

/** Context pressure as a quiet pill; it only speaks up near the limit. */
function ContextPill({ context }: { context: ContextUsage }) {
	const high = context.percent >= 80;
	return (
		<span
			className={
				high
					? "inline-flex items-center gap-1 rounded-full bg-muted px-2 py-0.5 font-mono text-2xs text-destructive"
					: "inline-flex items-center gap-1 rounded-full bg-muted px-2 py-0.5 font-mono text-2xs text-muted-foreground"
			}
			title={`对话容量已用 ${context.tokens} / ${context.contextWindow}。未发消息时也有占用：系统提示词、工具定义和项目说明会先占一部分。`}
		>
			对话容量 {Math.round(context.percent)}%
			{high && <span className="ml-1 font-sans">接近上限</span>}
		</span>
	);
}

/** The composer's bottom row: attach, commands, context, hint, stop and send. */
export function ComposerToolbar({
	onAttach,
	onSlash,
	context,
	showStop,
	onStop,
	canSend,
	ready,
	sent,
	planeRef,
}: {
	onAttach: (files: File[]) => void;
	onSlash: (() => void) | null;
	context: ContextUsage | null;
	showStop: boolean;
	onStop: () => void;
	canSend: boolean;
	ready: boolean;
	sent: boolean;
	planeRef: RefObject<HTMLSpanElement | null>;
}) {
	const pickerRef = useRef<HTMLInputElement | null>(null);
	return (
		<div className="flex items-center gap-1 px-1 pt-1">
			<input
				ref={pickerRef}
				type="file"
				accept="image/*"
				multiple
				className="hidden"
				onChange={(event) => {
					onAttach([...(event.target.files ?? [])]);
					event.target.value = "";
				}}
			/>
			<button
				type="button"
				aria-label="添加图片"
				title="添加图片"
				className={ICON_BUTTON}
				onClick={() => pickerRef.current?.click()}
			>
				<ImagePlus size={15} strokeWidth={1.5} aria-hidden="true" />
			</button>

			{onSlash && (
				<button
					type="button"
					aria-label="插入命令"
					title="输入 / 使用命令"
					className={ICON_BUTTON}
					onClick={onSlash}
				>
					<Slash size={15} strokeWidth={1.5} aria-hidden="true" />
				</button>
			)}

			{context && (
				<span className="ml-1">
					<ContextPill context={context} />
				</span>
			)}

			<span className="min-w-0 flex-1" />

			{!showStop && (
				<span
					aria-hidden="true"
					className="composer-key-hint mr-1 hidden text-2xs text-muted-foreground sm:inline"
				>
					<kbd className="font-mono">Enter</kbd> 发送，<kbd className="font-mono">Shift+Enter</kbd>{" "}
					换行
				</span>
			)}

			{showStop ? (
				<button
					type="button"
					className="minds-pressable inline-flex h-8 min-w-20 items-center justify-center gap-1.5 rounded-full bg-foreground px-3.5 text-sm text-background hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					title="停止当前任务（Esc）"
					onClick={onStop}
				>
					<Square size={10} strokeWidth={2} fill="currentColor" aria-hidden="true" />
					停止
				</button>
			) : (
				<button
					type="submit"
					disabled={!canSend}
					data-done={sent ? "" : undefined}
					title={ready ? undefined : "有附件还没读取完"}
					className="minds-pressable inline-flex h-8 items-center gap-1.5 rounded-full bg-primary px-3.5 text-sm text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:outline-none disabled:cursor-not-allowed disabled:bg-muted disabled:text-muted-foreground"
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
			)}
		</div>
	);
}
