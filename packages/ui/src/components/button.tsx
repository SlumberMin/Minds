import type { ButtonHTMLAttributes, ReactNode } from "react";
import { cn } from "../lib/cn";

/**
 * The one button the product uses.
 *
 * Every control in Minds used to carry its own inline className, which meant
 * press feedback, focus rings and loading states were re-invented per call
 * site. This component fixes the three things that must never vary: the press
 * scale, the focus ring, and what "busy" looks like.
 *
 * Variants differ in weight, not in kind: primary is the one filled action on
 * a screen, secondary is the default, ghost is for dense rows.
 */

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "sm" | "md" | "lg";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
	variant?: ButtonVariant;
	size?: ButtonSize;
	/** Shows the busy dots and blocks interaction. */
	loading?: boolean;
	/** Replaces the label while loading (screen readers read the label too). */
	loadingLabel?: string;
	icon?: ReactNode;
}

const VARIANTS: Record<ButtonVariant, string> = {
	primary:
		"bg-primary text-primary-foreground hover:bg-primary/90 border border-transparent shadow-sm",
	secondary: "bg-background text-foreground hover:bg-accent border border-border",
	ghost: "bg-transparent text-foreground hover:bg-accent/60 border border-transparent",
	danger:
		"bg-destructive text-destructive-foreground hover:bg-destructive/90 border border-transparent",
};

const SIZES: Record<ButtonSize, string> = {
	sm: "h-6 px-2 text-2xs gap-1 rounded-md",
	md: "h-7 px-2.5 text-xs gap-1.5 rounded-md",
	lg: "h-8 px-3 text-xs gap-1.5 rounded-lg",
};

export function Button({
	variant = "secondary",
	size = "md",
	loading = false,
	loadingLabel,
	icon,
	className,
	children,
	disabled,
	type = "button",
	...rest
}: ButtonProps) {
	return (
		<button
			{...rest}
			type={type}
			disabled={disabled || loading}
			aria-busy={loading || undefined}
			aria-label={
				loading
					? (loadingLabel ?? (typeof children === "string" ? children : undefined))
					: rest["aria-label"]
			}
			className={cn(
				"minds-pressable inline-flex items-center justify-center font-medium",
				"focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
				"disabled:pointer-events-none disabled:opacity-40",
				VARIANTS[variant],
				SIZES[size],
				className,
			)}
		>
			{loading ? <LoadingDots /> : children}
			{loading ? null : icon}
		</button>
	);
}

/**
 * A square button for one glyph.
 *
 * Optical centring matters more than geometric centring here: icons are
 * usually drawn slightly off-centre in their box, so the glyph sits a touch
 * above the middle.
 */
export function IconButton({
	label,
	className,
	children,
	size = "md",
	...rest
}: Omit<ButtonProps, "icon" | "children"> & { label: string; children: ReactNode }) {
	return (
		<Button
			{...rest}
			size={size}
			aria-label={label}
			title={label}
			className={cn("px-0", size === "sm" ? "w-6" : size === "lg" ? "w-8" : "w-7", className)}
		>
			<span className="-mt-px inline-flex items-center justify-center">{children}</span>
		</Button>
	);
}

/** Three dots breathing in turn — the app never shows a spinner. */
function LoadingDots() {
	return (
		<span className="inline-flex items-center gap-1">
			<span className="minds-loading-dot size-1 rounded-full bg-current" />
			<span
				className="minds-loading-dot size-1 rounded-full bg-current"
				style={{ animationDelay: "120ms" }}
			/>
			<span
				className="minds-loading-dot size-1 rounded-full bg-current"
				style={{ animationDelay: "240ms" }}
			/>
		</span>
	);
}
