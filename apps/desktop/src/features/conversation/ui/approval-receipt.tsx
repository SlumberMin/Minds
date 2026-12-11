/**
 * Receipt shown after a successful submission.
 *
 * Replaces the interaction card with a brief summary of what was chosen,
 * so the user can see their decision in context instead of the card vanishing.
 */
import { Check } from "lucide-react";
import type { ApprovalOutcome } from "../model/submission-state";

export function ApprovalReceipt({ outcome }: { outcome: ApprovalOutcome }) {
	return (
		<section
			aria-label="已处理"
			className="minds-enter inline-flex max-w-full items-center gap-2 rounded-full border border-border bg-muted px-2.5 py-1 text-2xs text-muted-foreground"
		>
			<span
				aria-hidden="true"
				className="flex size-4 shrink-0 items-center justify-center rounded-full bg-[var(--tint-soft)] text-primary"
			>
				<Check size={10} strokeWidth={2.5} />
			</span>
			{outcome.tool ? (
				<>
					<span className="truncate font-mono text-foreground">{outcome.tool}</span>
					<span aria-hidden="true">·</span>
				</>
			) : null}
			<span className="shrink-0 text-foreground">{outcome.choice}</span>
		</section>
	);
}
