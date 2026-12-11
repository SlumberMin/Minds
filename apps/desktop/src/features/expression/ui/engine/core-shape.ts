/**
 * Where each particle of the Agent Core sits, per expression.
 *
 * Fibonacci-sphere directions and the yaw/tilt orthographic projection are
 * rewritten from thinking-orbs (MIT, Jakub Antalik; Schoolees adaptation).
 * Each expression is a function of time, not a timeline: that is what lets
 * two expressions blend point by point during a transition.
 *
 * Every expression has its own silhouette, not just its own colour:
 * greeting gathers and nods, thinking scans with orbiting thoughts,
 * celebrate hops and bursts, attention raises a "!", error shakes its head
 * and shows a "×", success draws a check.
 */

import type { AgentExpression } from "@minds/expression";

export type Vec = [number, number, number];

export interface ShapeParams {
	energy: number;
	speed: number;
	wobble: number;
}

const GOLDEN = Math.PI * (3 - Math.sqrt(5));

export function fib(i: number, n: number): Vec {
	const y = 1 - (2 * (i + 0.5)) / n;
	const r = Math.sqrt(Math.max(0, 1 - y * y));
	const a = i * GOLDEN;
	return [r * Math.cos(a), y, r * Math.sin(a)];
}

export function hash(i: number): number {
	const h = Math.sin(i * 12.9898 + 4.1) * 43758.5453;
	return h - Math.floor(h);
}

export function rotate([x, y, z]: Vec, yaw: number, tilt: number): Vec {
	const cy = Math.cos(yaw);
	const sy = Math.sin(yaw);
	const x1 = x * cy + z * sy;
	const z1 = -x * sy + z * cy;
	const ct = Math.cos(tilt);
	const st = Math.sin(tilt);
	return [x1, y * ct - z1 * st, y * st + z1 * ct];
}

export const clamp01 = (v: number): number => Math.min(1, Math.max(0, v));
export const easeOut = (v: number): number => 1 - (1 - clamp01(v)) ** 3;

const lerp = (a: number, b: number, k: number) => a + (b - a) * k;
const lerpV = (a: Vec, b: Vec, k: number): Vec => [
	lerp(a[0], b[0], k),
	lerp(a[1], b[1], k),
	lerp(a[2], b[2], k),
];
const segment = (a: Vec, b: Vec, u: number): Vec => lerpV(a, b, clamp01(u));

type Glyph = "check" | "bang" | "cross";

/** Glyph strokes in unit space, y up, drawn in front of the orb. */
function glyphPoint(kind: Glyph, u: number): Vec {
	switch (kind) {
		case "check":
			return u < 0.34
				? segment([-0.5, 0.02, 0], [-0.14, -0.34, 0], u / 0.34)
				: segment([-0.14, -0.34, 0], [0.55, 0.42, 0], (u - 0.34) / 0.66);
		case "bang": {
			if (u < 0.75) return segment([0, 0.66, 0], [0, -0.16, 0], u / 0.75);
			const angle = u * 60;
			return [Math.cos(angle) * 0.07, -0.48 + Math.sin(angle) * 0.07, 0];
		}
		case "cross":
			return u < 0.5
				? segment([-0.42, 0.42, 0], [0.42, -0.42, 0], u / 0.5)
				: segment([-0.42, -0.42, 0], [0.42, 0.42, 0], (u - 0.5) / 0.5);
	}
}

export interface ShapePoint {
	v: Vec;
	/** Alpha multiplier, 0–1. */
	a: number;
}

/**
 * @param t     seconds on the shared clock (continuous motion)
 * @param local seconds since this expression started (one-shot motion)
 */
export function shapePoint(
	expression: AgentExpression,
	i: number,
	n: number,
	t: number,
	local: number,
	p: ShapeParams,
): ShapePoint {
	const d = fib(i, n);
	const h = hash(i);
	const e = p.energy;
	let v: Vec = d;
	let r = 1;
	let a = 1;
	let yawExtra = 0;
	let tilt = 0.38;
	const off: Vec = [0, 0, 0];
	let sx = 1;
	let sy = 1;
	let glyph: { kind: Glyph; form: number; share: number } | null = null;

	switch (expression) {
		case "idle":
			r = 0.93 + 0.035 * Math.sin(t * 0.9);
			a = 0.7;
			break;
		case "greeting": {
			// Flies in from all around, then nods hello twice.
			const gather = easeOut(local / 1.1);
			r = 1 + (1 - gather) * (0.6 + 0.9 * h);
			a = 0.1 + 0.9 * gather;
			yawExtra = (1 - gather) * 3;
			const q = local - 0.9;
			const nod = q > 0 ? Math.exp(-2.2 * q) * Math.sin(q * 9) : 0;
			off[1] = 0.12 * nod;
			tilt += 0.35 * nod;
			break;
		}
		case "thinking": {
			if (i % 7 === 0) {
				// Three small thoughts orbiting outside the core.
				const k = Math.floor(i / 7) % 3;
				const angle = t * (0.9 + 0.4 * k) * p.speed + k * 2.1 + h * 0.5;
				v = [Math.cos(angle) * 1.42, Math.sin(angle * 0.7 + k) * 0.35, Math.sin(angle) * 1.42];
				a = 0.9;
			} else {
				// A bright latitude band scanning up and down a slightly compressed core.
				const band = Math.sin(t * 1.4 * p.speed);
				const near = Math.exp(-((d[1] - band) ** 2) / 0.03);
				r = 0.82 + 0.22 * near * e + 0.04 * p.wobble * Math.sin(t * 2 + h * 6);
				a = 0.3 + 0.7 * near;
				sy = 0.9;
			}
			break;
		}
		case "working": {
			if (i % 2 === 0) {
				r = 0.6 + 0.03 * Math.sin(t * 2 + i);
				a = 0.8;
			} else {
				const lane = i % 3;
				const angle = (i / n) * Math.PI * 6 + t * (1.2 + 0.35 * lane) * (0.6 + e);
				v = rotate([Math.cos(angle), 0, Math.sin(angle)], 0, (lane - 1) * 0.75);
				r = 1.02 + 0.07 * lane;
			}
			break;
		}
		case "celebrate": {
			// Hops for joy three times with squash and stretch, bursts out and springs back, spins.
			const live = local < 2 ? Math.exp(-0.8 * local) : 0;
			const hop = Math.abs(Math.sin((local * Math.PI) / 0.6)) * live;
			off[1] = 0.34 * hop;
			const squash = 0.14 * Math.cos((local * Math.PI * 2) / 0.6) * live;
			sx = 1 + squash;
			sy = 1 - squash;
			const burst = Math.exp(-1.6 * local) * Math.max(0, Math.sin(4.2 * local + 0.15));
			const wave = local < 2.4 ? 0.12 * Math.sin(d[1] * 5 - local * 12) * Math.exp(-local) : 0;
			r = 1 + burst * (0.6 + 0.9 * h) * Math.min(1.3, e + 0.3) + wave;
			yawExtra = 7 * easeOut(local / 1.8);
			break;
		}
		case "attention": {
			// A ripple runs down the surface while a "!" stands in front.
			const front = 1 - 2 * ((t * 0.7) % 1);
			r = 1 + 0.025 * Math.sin(t * 3.4) + 0.09 * Math.exp(-((d[1] - front) ** 2) / 0.02);
			a = 0.55;
			tilt += 0.08 * Math.sin(t * 1.6);
			off[1] = 0.03 * Math.sin(t * 3.4);
			glyph = { kind: "bang", form: easeOut(local / 0.5), share: 0.4 };
			break;
		}
		case "error": {
			// Shakes its head, shrinks and droops, shows a "×" for a moment.
			off[0] = 0.2 * Math.sin(local * 22) * Math.exp(-3 * local);
			r = 1 - 0.18 * Math.exp(-2.4 * local);
			const droop = 0.14 * easeOut(local / 0.8);
			v = [d[0], d[1] - droop * ((1 - d[1]) / 2), d[2]];
			a = 0.6;
			glyph = {
				kind: "cross",
				form: easeOut(local / 0.35) * (1 - easeOut((local - 1.7) / 0.5)),
				share: 0.45,
			};
			break;
		}
		case "success":
			r = 0.96;
			glyph = {
				kind: "check",
				form: easeOut(local / 0.45) * (1 - easeOut((local - 1.05) / 0.45)),
				share: 1,
			};
			break;
	}

	r *= 1 + 0.03 * p.wobble * Math.sin(t * 1.3 + d[0] * 3);
	const yaw = t * 0.35 * p.speed + yawExtra;
	const turned = rotate([v[0] * r, v[1] * r, v[2] * r], yaw, tilt);
	const placed: Vec = [turned[0] * sx + off[0], turned[1] * sy + off[1], turned[2]];

	if (glyph && glyph.form > 0 && i / n < glyph.share) {
		const target = glyphPoint(glyph.kind, i / (n * glyph.share));
		const front: Vec = [target[0] * 0.9 + off[0], target[1] * 0.9 + off[1], 0.6];
		return { v: lerpV(placed, front, glyph.form), a: lerp(a, 1, glyph.form) };
	}
	return { v: placed, a };
}

/** The settled moment of each expression, drawn when motion is off. */
export const STILL_LOCAL: Readonly<Record<AgentExpression, number>> = {
	idle: 4,
	greeting: 4,
	thinking: 4,
	working: 4,
	success: 0.7,
	celebrate: 4,
	attention: 4,
	error: 0.9,
};
