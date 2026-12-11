import {
	type ActiveExpression,
	type ExpressionPreferences,
	messageFor,
	type PersonalityParams,
	type ExpressionSurface as SurfaceKind,
} from "@minds/expression";
import { AnimatePresence, motion } from "motion/react";
import { AgentCore } from "./agent-core";

interface Props {
	active: ActiveExpression;
	personality: PersonalityParams;
	preferences: ExpressionPreferences;
	surface?: SurfaceKind;
	size: number;
	paused?: boolean;
	/** Dock-sized surfaces carry no caption. */
	caption?: boolean;
}

/** Agent Core plus its words. Motion and copy stay separate: the caption only reads the message. */
export function ExpressionSurface({
	active,
	personality,
	preferences,
	surface = "core",
	size,
	paused,
	caption = true,
}: Props) {
	const text = messageFor(active.expression, active.message, active.since);
	const still = !preferences.enabled || preferences.reducedMotion;
	return (
		<div className="flex flex-col items-center gap-3">
			<AgentCore
				active={active}
				personality={personality}
				preferences={preferences}
				surface={surface}
				size={size}
				paused={paused}
				label={text}
			/>
			{caption ? (
				<div className="h-5 text-sm text-muted-foreground" role="status" aria-live="polite">
					<AnimatePresence mode="wait" initial={false}>
						<motion.p
							key={`${active.expression}:${text}`}
							initial={still ? false : { opacity: 0, y: 4 }}
							animate={{ opacity: 1, y: 0 }}
							exit={still ? { opacity: 0, transition: { duration: 0 } } : { opacity: 0, y: -4 }}
							transition={{ duration: 0.24, ease: [0.2, 0, 0, 1] }}
						>
							{text}
						</motion.p>
					</AnimatePresence>
				</div>
			) : null}
		</div>
	);
}
