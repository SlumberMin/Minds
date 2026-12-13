import { type ReactNode, useCallback, useEffect, useRef } from "react";
import { cn } from "../lib/cn";

/**
 * A switch with a travelling thumb and an ink-fill track.
 *
 * Adapted from UI Moments' "Ink Switch" (guanmo-ai/ui-moments, MIT): the track
 * fills from the knob outward via a clip-path circle, splash droplets scatter
 * on enable, and the knob squishes diagonally during travel. Timings come from
 * Minds' motion tokens; colours from theme tokens; reduced motion collapses to
 * an instant state swap. The thumb overshoots slightly on the way across (the
 * spring easing) — it reads as a physical detent rather than a slide.
 */
export interface SwitchProps {
	checked: boolean;
	onCheckedChange: (checked: boolean) => void;
	label: string;
	accessibleLabel?: string;
	description?: string;
	disabled?: boolean;
	className?: string;
	children?: ReactNode;
}

const prefersReducedMotion = (): boolean =>
	typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export function Switch({
	checked,
	onCheckedChange,
	label,
	accessibleLabel,
	description,
	disabled = false,
	className,
	children,
}: SwitchProps) {
	const trackRef = useRef<HTMLButtonElement>(null);
	// Animations from the last click, kept so the next click (or unmount)
	// cancels them instead of competing with them. A cleanup returned from
	// an event handler is never invoked by React, so this ref is the owner.
	const motionsRef = useRef<Animation[]>([]);

	useEffect(
		() => () => {
			for (const m of motionsRef.current) m.cancel();
			motionsRef.current = [];
		},
		[],
	);

	const handleClick = useCallback(() => {
		const next = !checked;
		onCheckedChange(next);

		for (const m of motionsRef.current) m.cancel();
		motionsRef.current = [];

		if (prefersReducedMotion()) {
			return;
		}

		const track = trackRef.current;
		if (!track || typeof track.animate !== "function") {
			return;
		}

		const knob = track.querySelector<HTMLElement>(".minds-ink-knob");
		const fill = track.querySelector<HTMLElement>(".minds-ink-fill");
		const drops = track.querySelectorAll<HTMLElement>(".minds-ink-splash > i");

		const motions: Animation[] = [];

		if (knob) {
			motions.push(
				knob.animate(
					[
						{ scale: "1 1" },
						{ scale: "1.25 .85", offset: 0.32 },
						{ scale: ".94 1.06", offset: 0.68 },
						{ scale: "1 1" },
					],
					{ duration: 520, easing: "cubic-bezier(.3,.7,.4,1)" },
				),
			);
		}

		if (fill) {
			if (next) {
				motions.push(
					fill.animate(
						[
							{ clipPath: "circle(0px at 25% 50%)" },
							{ clipPath: "circle(14px at 25% 50%)", offset: 0.18 },
							{ clipPath: "circle(120% at 25% 50%)" },
						],
						{ duration: 640, easing: "cubic-bezier(.2,.75,.25,1)" },
					),
				);
			} else {
				motions.push(
					fill.animate(
						[
							{ clipPath: "circle(120% at 75% 50%)" },
							{ clipPath: "circle(18px at 75% 50%)", offset: 0.7 },
							{ clipPath: "circle(0px at 75% 50%)" },
						],
						{ duration: 460, easing: "cubic-bezier(.5,0,.3,1)" },
					),
				);
			}
		}

		if (next && drops.length > 0) {
			drops.forEach((drop, index) => {
				const angle = (-60 + index * 60) * (Math.PI / 180);
				const x = Math.cos(angle) * (22 + index * 4);
				const y = Math.sin(angle) * 14;
				motions.push(
					drop.animate(
						[
							{ opacity: 1, transform: "translate(0, 0) scale(1)" },
							{
								opacity: 1,
								transform: `translate(${x}px, ${y}px) scale(.9)`,
								offset: 0.55,
							},
							{
								opacity: 0,
								transform: `translate(${x * 1.25}px, ${y * 1.25}px) scale(0)`,
							},
						],
						{
							duration: 460,
							delay: 40 + index * 30,
							easing: "cubic-bezier(.2,.8,.3,1)",
						},
					),
				);
			});
		}

		// Cancellation on fast toggles and unmount rejects the Web Animations
		// finished promise, even though no further work depends on it.
		for (const motion of motions) void motion.finished.catch(() => undefined);
		motionsRef.current = motions;
	}, [checked, onCheckedChange]);

	return (
		<label
			className={cn(
				"flex items-start gap-3",
				disabled ? "opacity-40" : "cursor-pointer",
				className,
			)}
		>
			<button
				ref={trackRef}
				type="button"
				role="switch"
				aria-checked={checked}
				aria-label={accessibleLabel ?? label}
				disabled={disabled}
				data-checked={checked ? "true" : undefined}
				onClick={handleClick}
				className={cn(
					"minds-switch-track minds-ink-track relative h-5 w-9 shrink-0 rounded-full focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
					checked ? "bg-primary text-primary" : "bg-muted-foreground text-primary",
				)}
			>
				<span className="minds-ink-fill" aria-hidden="true" />
				<span className="minds-ink-splash" aria-hidden="true">
					<i />
					<i />
					<i />
				</span>
				<span
					data-state={checked ? "on" : "off"}
					className="minds-ink-knob minds-switch-thumb absolute top-0.5 left-0.5 size-4 rounded-full bg-primary-foreground"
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
