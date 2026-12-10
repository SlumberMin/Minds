import { cn } from "../lib/cn";

/**
 * A breathing orb indicator for agent thinking state.
 *
 * Three dots that pulse in sequence — scale + opacity — like a slow breath.
 * Pure CSS animation (minds-breath keyframes in motion.css); no JS needed
 * beyond rendering. Replaces the older bouncing-dot pattern with a calmer,
 * more Apple-like feel.
 */
export interface BreathOrbProps {
	count?: number;
	size?: number;
	className?: string;
	label?: string;
}

export function BreathOrb({
	count = 3,
	size = 10,
	className,
	label = "正在思考…",
}: BreathOrbProps) {
	const orbs = Array.from({ length: count }, (_, i) => `orb-${i}`);

	return (
		<span
			className={cn("inline-flex items-center gap-1.5", className)}
			role="status"
			aria-live="polite"
			aria-label={label}
		>
			{orbs.map((id) => (
				<span
					key={id}
					className="minds-breath-orb"
					style={{ "--breath-size": `${size}px` } as React.CSSProperties}
				/>
			))}
		</span>
	);
}
