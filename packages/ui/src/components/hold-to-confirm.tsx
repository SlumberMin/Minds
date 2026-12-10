import { useCallback, useRef, useState } from "react";
import { cn } from "../lib/cn";

/**
 * A button that requires a sustained press to confirm a destructive action.
 *
 * Adapted from UI Moments' "Hold to Confirm" (guanmo-ai/ui-moments, MIT): a
 * fill bar sweeps left-to-right while held; the label trembles past 55%; on
 * completion the button collapses to a circle with a drawn checkmark, then
 * resets after 1.8 s. Timings come from Minds' motion tokens; reduced motion
 * collapses to an instant confirm on click.
 */
export interface HoldToConfirmProps {
	onConfirm: () => void | Promise<void>;
	label?: string;
	icon?: React.ReactNode;
	duration?: number;
	className?: string;
	disabled?: boolean;
}

const prefersReducedMotion = (): boolean =>
	typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export function HoldToConfirm({
	onConfirm,
	label = "长按确认",
	icon,
	duration = 1100,
	className,
	disabled = false,
}: HoldToConfirmProps) {
	const [phase, setPhase] = useState<"idle" | "holding" | "done">("idle");
	const buttonRef = useRef<HTMLButtonElement>(null);
	const fillRef = useRef<HTMLSpanElement>(null);
	const labelRef = useRef<HTMLSpanElement>(null);
	const holdTimer = useRef<number | null>(null);
	const resetTimer = useRef<number | null>(null);
	const progressRef = useRef<Animation | null>(null);
	const trembleRef = useRef<Animation | null>(null);
	const startedAt = useRef(0);
	const pointerId = useRef<number | null>(null);

	const cancelMotions = useCallback(() => {
		progressRef.current?.cancel();
		trembleRef.current?.cancel();
		progressRef.current = null;
		trembleRef.current = null;
	}, []);

	const release = useCallback(() => {
		if (phase !== "holding") return;
		if (holdTimer.current !== null) {
			window.clearTimeout(holdTimer.current);
			holdTimer.current = null;
		}

		const fill = fillRef.current;
		const scaleValue = fill ? (getComputedStyle(fill).scale ?? "0 1") : "0 1";
		const parts = scaleValue.split(" ");
		const amount = parseFloat(parts[0] ?? "0") || 0;
		cancelMotions();

		if (fill) {
			fill.style.scale = `${amount} 1`;
			fill.animate([{ scale: `${amount} 1` }, { scale: "0 1" }], {
				duration: 200,
				easing: "cubic-bezier(.2,0,0,1)",
				fill: "forwards",
			});
		}

		if (performance.now() - startedAt.current < 240) {
			// Too short — no feedback needed, the fill already retracted.
		}

		setPhase("idle");
	}, [phase, cancelMotions]);

	const start = useCallback(
		(event: React.PointerEvent) => {
			if (phase !== "idle" || disabled) return;
			event.preventDefault();
			startedAt.current = performance.now();
			pointerId.current = event.pointerId;
			setPhase("holding");

			const fill = fillRef.current;
			const labelEl = labelRef.current;

			if (!prefersReducedMotion() && fill) {
				progressRef.current = fill.animate([{ scale: "0 1" }, { scale: "1 1" }], {
					duration,
					easing: "cubic-bezier(.45,0,.6,1)",
					fill: "forwards",
				});
				if (labelEl) {
					trembleRef.current = labelEl.animate(
						[
							{ translate: "0 0" },
							{ translate: "-.6px 0" },
							{ translate: ".6px 0" },
							{ translate: "0 0" },
						],
						{ duration: 110, iterations: Number.POSITIVE_INFINITY, delay: duration * 0.55 },
					);
				}
			}

			holdTimer.current = window.setTimeout(() => {
				cancelMotions();
				if (fill) fill.style.scale = "1 1";
				setPhase("done");
				void Promise.resolve(onConfirm()).then(() => {
					resetTimer.current = window.setTimeout(() => {
						if (fill) fill.style.scale = "0 1";
						setPhase("idle");
					}, 1800);
				});
			}, duration);
		},
		[phase, disabled, duration, onConfirm, cancelMotions],
	);

	const handlePointerUp = useCallback(() => {
		release();
	}, [release]);

	const handleKeyDown = useCallback(
		(event: React.KeyboardEvent) => {
			if (event.key !== " " && event.key !== "Enter") return;
			event.preventDefault();
			if (!event.repeat && phase === "idle") {
				start({ pointerId: -1 } as React.PointerEvent);
			}
		},
		[phase, start],
	);

	const handleKeyUp = useCallback(
		(event: React.KeyboardEvent) => {
			if (event.key === " " || event.key === "Enter") release();
		},
		[release],
	);

	return (
		<button
			ref={buttonRef}
			type="button"
			data-done={phase === "done" ? "" : undefined}
			data-holding={phase === "holding" ? "" : undefined}
			disabled={disabled || phase === "done"}
			aria-label={phase === "done" ? "已确认" : undefined}
			className={cn(
				"minds-hold minds-pill inline-flex items-center justify-center gap-2 rounded-full border border-border px-5 text-xs font-semibold",
				className,
			)}
			onPointerDown={start}
			onPointerUp={handlePointerUp}
			onPointerLeave={handlePointerUp}
			onPointerCancel={handlePointerUp}
			onKeyDown={handleKeyDown}
			onKeyUp={handleKeyUp}
			onBlur={release}
		>
			<span className="minds-hold-fill" ref={fillRef} aria-hidden="true" />
			<span className="minds-hold-label" ref={labelRef}>
				{icon}
				{label}
			</span>
			<svg className="minds-hold-check" viewBox="0 0 24 24" aria-hidden="true">
				<path d="M5 12.5l4.5 4.5L19 7.5" />
			</svg>
		</button>
	);
}
