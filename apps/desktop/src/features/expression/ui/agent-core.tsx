import {
	type ActiveExpression,
	type ExpressionPreferences,
	type ExpressionSurface,
	type PersonalityParams,
	resolvePlan,
} from "@minds/expression";
import { useEffect, useMemo, useRef } from "react";
import { paintFrame } from "./engine/core-painter";
import { clamp01, STILL_LOCAL } from "./engine/core-shape";
import { FrameLoop } from "./engine/frame-loop";

export interface AgentCoreProps {
	active: ActiveExpression;
	personality: PersonalityParams;
	preferences: ExpressionPreferences;
	surface?: ExpressionSurface;
	size: number;
	paused?: boolean;
	/** Accessible description of what the agent is doing. */
	label: string;
	className?: string;
}

const BLEND_MS = 420;

function readColor(element: Element, token: string): string {
	const value = getComputedStyle(element).getPropertyValue(token).trim();
	return value || getComputedStyle(element).color;
}

/**
 * The Agent Core. React renders it only when the expression changes; every
 * frame in between reads refs, so streaming chat never pays for the orb.
 */
export function AgentCore({
	active,
	personality,
	preferences,
	surface = "core",
	size,
	paused = false,
	label,
	className,
}: AgentCoreProps) {
	const canvasRef = useRef<HTMLCanvasElement>(null);
	const loopRef = useRef<FrameLoop | null>(null);
	const plan = useMemo(
		() => resolvePlan(active, personality, preferences, surface),
		[active, personality, preferences, surface],
	);
	const live = useRef({
		plan,
		paused,
		color: "",
		previous: null as { expression: ActiveExpression["expression"]; since: number } | null,
		changedAt: 0,
	});

	useEffect(() => {
		const canvas = canvasRef.current;
		if (!canvas) return;
		const loop = new FrameLoop(canvas, size, (ctx, now) => {
			const s = live.current;
			const moving = s.plan.animate && !s.paused;
			const mix = moving && s.previous ? clamp01((now - s.changedAt) / BLEND_MS) : 1;
			paintFrame(ctx, {
				size,
				t: now / 1000,
				local: moving ? (now - s.plan.since) / 1000 : STILL_LOCAL[s.plan.expression],
				plan: s.plan,
				previous:
					s.previous && mix < 1
						? { expression: s.previous.expression, local: (now - s.previous.since) / 1000 }
						: null,
				mix,
				color: s.color,
			});
		});
		loopRef.current = loop;

		// Theme switches change the token values; re-read and repaint.
		const recolor = () => {
			live.current.color = readColor(canvas, live.current.plan.colorToken);
			loop.invalidate();
		};
		const observer = new MutationObserver(recolor);
		observer.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
		return () => {
			observer.disconnect();
			loop.destroy();
			loopRef.current = null;
		};
	}, [size]);

	useEffect(() => {
		const s = live.current;
		const canvas = canvasRef.current;
		const changed = s.plan.expression !== plan.expression || s.plan.since !== plan.since;
		if (changed) {
			s.previous = { expression: s.plan.expression, since: s.plan.since };
			s.changedAt = performance.now();
		}
		s.plan = plan;
		s.paused = paused;
		if (canvas) s.color = readColor(canvas, plan.colorToken);
		const loop = loopRef.current;
		if (!loop) return;
		loop.configure({ fps: plan.fps, animate: plan.animate && !paused });
		// A paused orb keeps its frozen frame; a still (reduced-motion) one shows the new state.
		if (!paused) loop.invalidate();
	}, [plan, paused]);

	return (
		<canvas
			ref={canvasRef}
			role="img"
			aria-label={label}
			className={className}
			data-expression={plan.expression}
			style={{ width: size, height: size }}
		/>
	);
}
