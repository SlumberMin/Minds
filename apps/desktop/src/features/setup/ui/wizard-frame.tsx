import { cn } from "@minds/ui";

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
	return (
		<div className="mx-auto flex w-full max-w-xl flex-col">
			<ol className="flex items-center gap-1.5" aria-label={`第 ${step} 步，共 ${total} 步`}>
				{PROGRESS_SLOTS.slice(0, total).map((slot) => (
					<li
						key={slot}
						aria-current={slot === step ? "step" : undefined}
						className={cn("h-0.5 flex-1 rounded-full", slot <= step ? "bg-primary" : "bg-border")}
					/>
				))}
			</ol>

			<h1 className="mt-6 text-xl font-semibold tracking-tight">{title}</h1>
			<p className="mt-1.5 text-sm leading-relaxed text-muted-foreground">{description}</p>

			<div className="mt-6">{children}</div>

			{onBack && (
				<button
					type="button"
					className="mt-6 self-start rounded-md px-1 py-1 text-2xs text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={onBack}
				>
					← {backLabel}
				</button>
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
