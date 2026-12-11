import type { UiAnswer } from "@minds/runtime-contract";
import { BUTTON_GHOST, BUTTON_PRIMARY } from "./interaction-styles";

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
			{hint && <span className="mr-auto text-2xs text-muted-foreground">{hint}</span>}
			<button
				type="button"
				disabled={busy}
				className={hint ? BUTTON_GHOST : `ml-auto ${BUTTON_GHOST}`}
				onClick={() => onAnswer({ kind: "cancel", requestId })}
			>
				跳过
			</button>
			<button
				type="button"
				disabled={!canSubmit || busy}
				className={BUTTON_PRIMARY}
				onClick={onSubmit}
			>
				{busy ? "提交中…" : submitLabel}
			</button>
		</div>
	);
}
