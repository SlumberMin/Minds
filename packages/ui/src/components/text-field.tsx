import { type InputHTMLAttributes, type ReactNode, useId } from "react";
import { cn } from "../lib/cn";

/**
 * A labelled text field.
 *
 * Two rules it enforces for every call site: the label is always bound to the
 * input (no orphan placeholders), and a validation error shakes the field
 * once instead of only turning red — a still red border is easy to miss while
 * typing.
 */
export interface TextFieldProps extends InputHTMLAttributes<HTMLInputElement> {
	label: string;
	description?: string;
	error?: string | null;
	/** Rendered on the right of the label row (e.g. a count). */
	aside?: ReactNode;
}

export function TextField({
	label,
	description,
	error,
	aside,
	className,
	...rest
}: TextFieldProps) {
	const generatedId = useId();
	const inputId = rest.id ?? rest.name ?? generatedId;
	const errorId = error ? `${inputId}-error` : undefined;
	return (
		<div className="flex flex-col gap-1">
			<div className="flex items-baseline justify-between gap-2">
				<label className="text-2xs font-medium" htmlFor={inputId}>
					{label}
				</label>
				{aside}
			</div>
			<input
				{...rest}
				id={inputId}
				aria-invalid={error ? true : undefined}
				aria-describedby={error ? errorId : rest["aria-describedby"]}
				className={cn(
					"minds-field w-full rounded-md border bg-background px-2 py-1 text-xs outline-none",
					error ? "border-destructive" : "border-border",
					className,
				)}
			/>
			{/* key forces a remount so the shake animation replays per error */}
			{error && (
				<p key={error} id={errorId} role="alert" className="minds-shake text-2xs text-destructive">
					{error}
				</p>
			)}
			{!error && description && <p className="text-2xs text-muted-foreground">{description}</p>}
		</div>
	);
}
