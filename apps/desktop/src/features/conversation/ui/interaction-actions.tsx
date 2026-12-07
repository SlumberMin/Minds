import type { UiAnswer } from "@minds/runtime-contract";

interface InteractionActionsProps {
	requestId: string;
	canSubmit: boolean;
	busy: boolean;
	submitLabel: string;
	onSubmit: () => void;
	onAnswer: (answer: UiAnswer) => void;
	/** Optional hint shown next to the buttons, e.g. "Enter 提交". */
	hint?: string;
}

/**
 * Shared footer for every interaction card: one primary submit, one escape
 * hatch. Cancel is always available so a malformed request can never trap the
 * session — the runtime treats cancel as "no answer" and continues.
 */
export function InteractionActions({
	requestId,
	canSubmit,
	busy,
	submitLabel,
	onSubmit,
	onAnswer,
	hint,
}: InteractionActionsProps) {
	return (
		<div className="mt-3 flex items-center gap-2">
			<button
				type="button"
				disabled={!canSubmit || busy}
				className="rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
				onClick={onSubmit}
			>
				{busy ? "提交中…" : submitLabel}
			</button>
			<button
				type="button"
				disabled={busy}
				className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
				onClick={() => onAnswer({ kind: "cancel", requestId })}
			>
				跳过
			</button>
			{hint && <span className="ml-auto text-2xs text-muted-foreground">{hint}</span>}
		</div>
	);
}
