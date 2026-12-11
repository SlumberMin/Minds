/**
 * Personalities are parameters, not components. Every agent shares one
 * renderer; a personality only changes colour token, tempo and density.
 */

export const PERSONALITY_IDS = ["rational", "creative", "minimal", "custom"] as const;
export type PersonalityId = (typeof PERSONALITY_IDS)[number];

export interface PersonalityParams {
	/** CSS custom property holding the core colour. */
	colorToken: string;
	/** Tempo multiplier. */
	speed: number;
	/** Particle density multiplier. */
	particles: number;
	/** Number of halo rings, 0–3. */
	halo: number;
	/** Shape variation, 0 (rigid sphere) – 1 (soft, organic). */
	wobble: number;
}

export const PERSONALITIES: Readonly<Record<Exclude<PersonalityId, "custom">, PersonalityParams>> =
	{
		rational: {
			colorToken: "--aes-core-rational",
			speed: 0.85,
			particles: 1,
			halo: 2,
			wobble: 0.2,
		},
		creative: {
			colorToken: "--aes-core-creative",
			speed: 1.15,
			particles: 1.3,
			halo: 3,
			wobble: 1,
		},
		minimal: { colorToken: "--aes-core-minimal", speed: 0.7, particles: 0.25, halo: 1, wobble: 0 },
	};

const clamp = (value: number, min: number, max: number) =>
	Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : min;

export function resolvePersonality(
	id: PersonalityId,
	custom: Partial<PersonalityParams> = {},
): PersonalityParams {
	const base = id === "custom" ? PERSONALITIES.rational : PERSONALITIES[id];
	if (id !== "custom") return base;
	return {
		colorToken: custom.colorToken?.startsWith("--aes-") ? custom.colorToken : base.colorToken,
		speed: clamp(custom.speed ?? base.speed, 0.3, 2),
		particles: clamp(custom.particles ?? base.particles, 0, 1.5),
		halo: Math.round(clamp(custom.halo ?? base.halo, 0, 3)),
		wobble: clamp(custom.wobble ?? base.wobble, 0, 1),
	};
}
