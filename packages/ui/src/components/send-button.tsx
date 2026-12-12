import { useCallback, useEffect, useRef, useState } from "react";
import { cn } from "../lib/cn";

/**
 * A send button with a paper-plane fly-away animation.
 *
 * Adapted from UI Moments' "Paper Plane" (guanmo-ai/ui-moments, MIT): on send
 * the plane icon flies out to the upper-right and fades, then returns from the
 * opposite side after 1.6 s. The label swaps via .minds-swap. Reduced motion
 * collapses to an instant label swap.
 */
export interface SendButtonProps {
	onSend: () => void;
	disabled?: boolean;
	label?: string;
	sentLabel?: string;
	className?: string;
}

const prefersReducedMotion = (): boolean =>
	typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export function SendButton({
	onSend,
	disabled = false,
	label = "发送",
	sentLabel = "已发送",
	className,
}: SendButtonProps) {
	const [sent, setSent] = useState(false);
	const planeRef = useRef<HTMLSpanElement>(null);
	const busyRef = useRef(false);

	const resetTimer = useRef<number | null>(null);

	useEffect(
		() => () => {
			if (resetTimer.current !== null) window.clearTimeout(resetTimer.current);
		},
		[],
	);

	const handleClick = useCallback(() => {
		if (busyRef.current || disabled) return;
		busyRef.current = true;
		setSent(true);
		try {
			onSend();
		} catch (error) {
			// A throwing onSend must not wedge the button in its sent state.
			busyRef.current = false;
			setSent(false);
			throw error;
		}

		const plane = planeRef.current;
		const motion = !prefersReducedMotion() && plane;

		if (motion) {
			plane.animate(
				[
					{ transform: "none", opacity: 1 },
					{ transform: "translate(-4px, 3px) rotate(8deg)", opacity: 1, offset: 0.2 },
					{ transform: "translate(70px, -46px) rotate(-14deg) scale(.5)", opacity: 0 },
				],
				{ duration: 560, easing: "cubic-bezier(.5,0,.75,0)", fill: "forwards" },
			);
		}

		resetTimer.current = window.setTimeout(() => {
			setSent(false);
			if (motion) {
				plane.animate(
					[
						{ transform: "translate(-60px, 18px) rotate(10deg) scale(.6)", opacity: 0 },
						{ transform: "none", opacity: 1 },
					],
					{ duration: 480, easing: "cubic-bezier(.2,.8,.3,1.15)", fill: "forwards" },
				);
			}
			busyRef.current = false;
		}, 1600);
	}, [disabled, onSend]);

	return (
		<button
			type="button"
			disabled={disabled}
			data-done={sent ? "" : undefined}
			onClick={handleClick}
			className={cn(
				"minds-pressable minds-send inline-flex h-9 items-center gap-1.5 rounded-lg bg-primary px-3 text-sm text-primary-foreground",
				"hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40",
				className,
			)}
		>
			<span ref={planeRef} className="minds-send-plane" aria-hidden="true">
				<svg viewBox="0 0 20 20" width="15" height="15" aria-hidden="true">
					<path
						d="M17.5 2.5 9 11M17.5 2.5l-5 15-3.5-6.5L2.5 7.5l15-5Z"
						fill="none"
						stroke="currentColor"
						strokeWidth="1.7"
						strokeLinecap="round"
						strokeLinejoin="round"
					/>
				</svg>
			</span>
			<span className="minds-swap">
				<span>{label}</span>
				<span aria-hidden="true">{sentLabel}</span>
			</span>
		</button>
	);
}
