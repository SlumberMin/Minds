import { Button, cn } from "@minds/ui";
import { ChevronLeft } from "lucide-react";

/** Slots are positional by design: slot N is the Nth step marker. */
const PROGRESS_SLOTS = [1, 2, 3, 4, 5, 6] as const;

interface WizardFrameProps {
	step: number;
	total: number;
	title: string;
	description: string;
	children: React.ReactNode;
	/** Back navigation, omitted on the first step. */
	onBack?: () => void;
	backLabel?: string;
}

/**
 * Shared chrome for every wizard step: a slim step indicator, the heading, the
 * body, and a single back affordance. Forward actions belong to each step so
 * they can be disabled based on that step's own validity.
 */
export function WizardFrame({
	step,
	total,
	title,
	description,
	children,
	onBack,
	backLabel = "返回",
}: WizardFrameProps) {
	const slots = PROGRESS_SLOTS.slice(0, total);
	const stateOf = (slot: number): "done" | "current" | "todo" =>
		slot < step ? "done" : slot === step ? "current" : "todo";

	return (
		<div className="wizard-card flex flex-col">
			<ol className="wizard-steps" aria-label={`第 ${step} 步，共 ${total} 步`}>
				{slots.map((slot) => (
					<li
						key={slot}
						className="flex flex-1 items-center gap-1.5 last:flex-none"
						aria-current={slot === step ? "step" : undefined}
					>
						<span className="wizard-step" data-state={stateOf(slot)}>
							{slot}
						</span>
						{slot < total && (
							<span
								className="wizard-step-line"
								data-state={slot < step ? "done" : "todo"}
								aria-hidden="true"
							/>
						)}
					</li>
				))}
			</ol>

			<div key={title} className="minds-enter">
				<p className="mt-6 text-2xs font-medium text-muted-foreground">
					步骤 {step} / {total}
				</p>
				<h1 className="mt-1 text-xl font-semibold tracking-tight">{title}</h1>
				<p className="mt-1.5 text-sm leading-relaxed text-muted-foreground">{description}</p>

				<div className="mt-6">{children}</div>
			</div>

			{onBack && (
				<Button
					variant="ghost"
					size="sm"
					className={cn("mt-6 self-start text-muted-foreground")}
					onClick={onBack}
				>
					<ChevronLeft className="size-3.5" aria-hidden="true" />
					{backLabel}
				</Button>
			)}
		</div>
	);
}

interface WizardButtonProps {
	children: React.ReactNode;
	onClick: () => void;
	disabled?: boolean;
	variant?: "primary" | "secondary" | "danger";
}

export function WizardButton({
	children,
	onClick,
	disabled,
	variant = "primary",
}: WizardButtonProps) {
	const styles = {
		primary: "bg-primary text-primary-foreground hover:opacity-90 disabled:opacity-40",
		secondary: "border border-border hover:bg-accent disabled:opacity-40",
		danger:
			"border border-destructive text-destructive hover:bg-destructive/10 disabled:opacity-40",
	} as const;

	return (
		<button
			type="button"
			disabled={disabled}
			className={cn(
				"rounded-md px-3.5 py-2 text-xs focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
				styles[variant],
			)}
			onClick={onClick}
		>
			{children}
		</button>
	);
}
