import { cn } from "@minds/ui";
import type { ReactNode } from "react";

/**
 * A switch with a travelling thumb.
 *
 * The thumb overshoots slightly on the way across (the spring easing) — it
 * reads as a physical detent rather than a slide. The row is the hit target:
 * clicking the label toggles it, which is what people try first.
 */
export interface SwitchProps {
	checked: boolean;
	onCheckedChange: (checked: boolean) => void;
	label: string;
	description?: string;
	disabled?: boolean;
	className?: string;
	children?: ReactNode;
}

export function Switch({
	checked,
	onCheckedChange,
	label,
	description,
	disabled = false,
	className,
	children,
}: SwitchProps) {
	return (
		<label
			className={cn(
				"flex items-start gap-3",
				disabled ? "opacity-40" : "cursor-pointer",
				className,
			)}
		>
			<button
				type="button"
				role="switch"
				aria-checked={checked}
				aria-label={label}
				disabled={disabled}
				onClick={() => onCheckedChange(!checked)}
				className={cn(
					"minds-switch-track relative mt-0.5 h-4 w-7 shrink-0 rounded-full border border-border",
					checked ? "bg-primary" : "bg-muted",
				)}
			>
				<span
					data-state={checked ? "on" : "off"}
					className={cn(
						"minds-switch-thumb absolute top-0.5 left-0.5 size-3 rounded-full bg-background shadow-sm",
						checked ? "bg-background" : "bg-muted-foreground",
					)}
				/>
			</button>
			<span className="min-w-0 flex-1">
				<span className="block text-xs">{label}</span>
				{description && (
					<span className="mt-0.5 block text-2xs text-muted-foreground">{description}</span>
				)}
				{children}
			</span>
		</label>
	);
}
