/**
 * Resolver: active expression + personality + preferences → a render plan of
 * plain numbers. The renderer reads the plan; it never decides policy.
 */

import type { PersonalityParams } from "./personality";
import type { AgentExpression, ExpressionIntensity } from "./protocol";
import type { ActiveExpression } from "./scheduler";

export type MotionLevel = "subtle" | "normal" | "expressive";
export type ExpressionSurface = "core" | "dock";

export interface ExpressionPreferences {
	enabled: boolean;
	level: MotionLevel;
	/** From `prefers-reduced-motion`; the OS setting always wins. */
	reducedMotion: boolean;
}

export const DEFAULT_PREFERENCES: ExpressionPreferences = {
	enabled: true,
	level: "normal",
	reducedMotion: false,
};

export interface RenderPlan {
	expression: AgentExpression;
	/** 0–1.6, how much is happening. */
	energy: number;
	speed: number;
	particleCount: number;
	haloCount: number;
	wobble: number;
	colorToken: string;
	/** False: draw one still frame and stop. */
	animate: boolean;
	fps: number;
	since: number;
}

const INTENSITY: Record<ExpressionIntensity, number> = { subtle: 0.6, normal: 1, emphatic: 1.35 };
const LEVEL: Record<MotionLevel, number> = { subtle: 0.6, normal: 1, expressive: 1.2 };

const BASE_ENERGY: Record<AgentExpression, number> = {
	idle: 0.15,
	greeting: 0.6,
	thinking: 0.55,
	working: 0.8,
	success: 0.75,
	celebrate: 1,
	attention: 0.45,
	error: 0.5,
};

const STATE_COLOR: Partial<Record<AgentExpression, string>> = {
	attention: "--aes-attention",
	error: "--aes-error",
	success: "--aes-success",
	celebrate: "--aes-success",
};

const PARTICLE_CAP: Record<ExpressionSurface, number> = { core: 160, dock: 40 };
const BASE_PARTICLES: Record<ExpressionSurface, number> = { core: 120, dock: 32 };

export function resolvePlan(
	active: ActiveExpression,
	personality: PersonalityParams,
	preferences: ExpressionPreferences,
	surface: ExpressionSurface,
): RenderPlan {
	const level = LEVEL[preferences.level];
	const energy = Math.min(
		1.6,
		BASE_ENERGY[active.expression] * INTENSITY[active.intensity] * level,
	);
	const particleCount = Math.min(
		PARTICLE_CAP[surface],
		Math.max(8, Math.round(BASE_PARTICLES[surface] * personality.particles * level)),
	);
	const idle = active.expression === "idle";
	return {
		expression: active.expression,
		energy,
		speed: personality.speed * (preferences.level === "subtle" ? 0.8 : 1),
		particleCount,
		haloCount: personality.halo,
		wobble: personality.wobble,
		colorToken: STATE_COLOR[active.expression] ?? personality.colorToken,
		animate: preferences.enabled && !preferences.reducedMotion,
		fps: idle ? (surface === "dock" ? 10 : 20) : surface === "dock" ? 30 : 60,
		since: active.since,
	};
}
