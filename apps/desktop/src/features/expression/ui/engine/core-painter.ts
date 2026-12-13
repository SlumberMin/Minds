/**
 * Paints one frame of the Agent Core: ambient core, halo, particles.
 *
 * ADR-0016: one hue per frame, energy as opacity and size, no blur or glow
 * filters, nothing drawn outside the canvas (dots are clamped to its edge).
 */

import type { AgentExpression, RenderPlan } from "@minds/expression";
import { clamp01, easeOut, hash, type ShapeParams, shapePoint } from "./core-shape";

export interface FrameInput {
	size: number;
	t: number;
	local: number;
	plan: RenderPlan;
	/** The expression being left, blended out while `mix` rises to 1. */
	previous: { expression: AgentExpression; local: number } | null;
	mix: number;
	color: string;
}

interface Dot {
	x: number;
	y: number;
	z: number;
	a: number;
}

const TAU = Math.PI * 2;
/** Core radius as a share of the canvas; dots never leave 0.47 of it. */
const CORE = 0.3;
const LIMIT = 0.47 / CORE;

/** Expanding ring waves: start times in seconds since the expression began. */
const WAVES: Partial<Record<AgentExpression, readonly number[]>> = {
	greeting: [0.9, 1.25],
	success: [0],
	celebrate: [0, 0.6, 1.2, 1.8],
};

function paintAmbient(ctx: CanvasRenderingContext2D, f: FrameInput, c: number, r: number): void {
	const breath = 0.5 - 0.5 * Math.cos(f.t * 1.1);
	const base = 0.035 + 0.03 * Math.min(1, f.plan.energy) + 0.015 * breath;
	for (let k = 0; k < 4; k++) {
		ctx.globalAlpha = base;
		ctx.beginPath();
		ctx.arc(c, c, r * (0.45 + 0.17 * k), 0, TAU);
		ctx.fill();
	}
}

function paintSparkles(
	ctx: CanvasRenderingContext2D,
	f: FrameInput,
	c: number,
	r: number,
	unit: number,
) {
	for (let k = 0; k < 12; k++) {
		const q = (f.local - k * 0.15) / 0.9;
		if (q <= 0 || q >= 1) continue;
		const glint = Math.sin(Math.PI * q);
		const angle = (k / 12) * TAU + f.local * 0.8 + hash(k) * 0.5;
		const dist = Math.min(r * LIMIT * 0.96, r * (1.15 + 0.4 * hash(k + 3)));
		const x = c + Math.cos(angle) * dist;
		const y = c + Math.sin(angle) * dist;
		const arm = unit * (2 + 4 * glint);
		ctx.globalAlpha = 0.75 * glint;
		ctx.beginPath();
		ctx.moveTo(x - arm, y);
		ctx.lineTo(x + arm, y);
		ctx.moveTo(x, y - arm);
		ctx.lineTo(x, y + arm);
		ctx.stroke();
	}
}

function paintHalo(ctx: CanvasRenderingContext2D, f: FrameInput, c: number, r: number): void {
	const { plan, t, local } = f;
	const unit = Math.max(0.75, f.size / 220);
	ctx.lineWidth = unit;

	if (plan.expression === "attention") {
		for (let k = 0; k < 2; k++) {
			const pulse = 0.5 - 0.5 * Math.cos(((t - k * 0.35) * TAU) / 1.8);
			ctx.globalAlpha = (0.14 + 0.32 * pulse) * (1 - 0.4 * k);
			ctx.lineWidth = unit * 1.5;
			ctx.beginPath();
			ctx.arc(c, c, r * (1.18 + 0.1 * k + 0.07 * pulse), 0, TAU);
			ctx.stroke();
		}
		ctx.lineWidth = unit;
	}

	if (plan.expression === "error" && local < 2) {
		// A cracked ring: arcs with gaps, jittering as the head shakes.
		ctx.globalAlpha = 0.5 * (1 - local / 2);
		ctx.lineWidth = unit * 1.4;
		for (let k = 0; k < 5; k++) {
			const start = (k / 5) * TAU + 0.3 * hash(k);
			const jitter = Math.sin(local * 30 + k) * Math.exp(-3 * local) * unit * 3;
			ctx.beginPath();
			ctx.arc(c, c, r * 1.22 + jitter, start, start + TAU / 5 - 0.35);
			ctx.stroke();
		}
		ctx.lineWidth = unit;
	}

	const spinning = plan.expression === "thinking" || plan.expression === "working";
	for (let k = 0; k < plan.haloCount; k++) {
		const radius = r * (1.26 + 0.15 * k) + Math.sin(t * 0.8 + k) * unit;
		ctx.globalAlpha = Math.max(0.04, 0.1 + 0.08 * Math.min(1, plan.energy) - 0.03 * k);
		ctx.beginPath();
		if (spinning) {
			const start = t * plan.speed * (0.5 + 0.25 * k) * (k % 2 === 0 ? 1 : -1);
			ctx.arc(c, c, radius, start, start + Math.PI * (1.1 + 0.3 * k));
		} else {
			ctx.arc(c, c, radius, 0, TAU);
		}
		ctx.stroke();
	}

	const loud = plan.expression === "celebrate";
	for (const start of WAVES[plan.expression] ?? []) {
		const q = (local - start) / 1.1;
		if (q < 0 || q >= 1) continue;
		ctx.globalAlpha = (1 - q) * (loud ? 0.6 : 0.45);
		ctx.lineWidth = unit * (loud ? 2 : 1) * (1 - 0.5 * q);
		ctx.beginPath();
		ctx.arc(c, c, r * (1 + 0.55 * easeOut(q)), 0, TAU);
		ctx.stroke();
	}
	ctx.lineWidth = unit;

	if (loud && local < 2.6) paintSparkles(ctx, f, c, r, unit);
}

export function paintFrame(ctx: CanvasRenderingContext2D, f: FrameInput): void {
	const { size, plan } = f;
	const c = size / 2;
	const r = size * CORE;
	ctx.clearRect(0, 0, size, size);
	ctx.fillStyle = f.color;
	ctx.strokeStyle = f.color;

	paintAmbient(ctx, f, c, r);
	paintHalo(ctx, f, c, r);

	const params: ShapeParams = { energy: plan.energy, speed: plan.speed, wobble: plan.wobble };
	const n = plan.particleCount;
	const mix = f.previous ? easeOut(f.mix) : 1;
	const dots: Dot[] = [];
	for (let i = 0; i < n; i++) {
		const now = shapePoint(plan.expression, i, n, f.t, f.local, params);
		let [x, y, z] = now.v;
		let a = now.a;
		if (f.previous && mix < 1) {
			const was = shapePoint(f.previous.expression, i, n, f.t, f.previous.local, params);
			x = was.v[0] + (x - was.v[0]) * mix;
			y = was.v[1] + (y - was.v[1]) * mix;
			z = was.v[2] + (z - was.v[2]) * mix;
			a = was.a + (a - was.a) * mix;
		}
		const len = Math.hypot(x, y);
		if (len > LIMIT) {
			x *= LIMIT / len;
			y *= LIMIT / len;
		}
		dots.push({ x: c + x * r, y: c - y * r, z, a });
	}

	dots.sort((p, q) => p.z - q.z);
	// Keep individual particles legible at title-bar scale.
	const scale = Math.max(0.92, size / 110);
	for (const dot of dots) {
		const depth = clamp01((dot.z + 1) / 2);
		ctx.globalAlpha = clamp01((0.22 + 0.62 * depth) * dot.a);
		ctx.beginPath();
		ctx.arc(dot.x, dot.y, (0.45 + 1.1 * depth) * scale, 0, TAU);
		ctx.fill();
	}
	ctx.globalAlpha = 1;
}
