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
			className="minds-enter rounded-xl border border-border bg-card/50 p-3"
		>
			<div className="flex items-center gap-2 text-2xs text-muted-foreground">
				<Check size={14} strokeWidth={2} className="shrink-0 text-muted-foreground" />
				{outcome.tool ? (
					<>
						<span>工具</span>
						<span className="font-mono text-foreground">{outcome.tool}</span>
						<span>·</span>
					</>
				) : null}
				<span className="text-foreground">{outcome.choice}</span>
			</div>
		</section>
	);
}
