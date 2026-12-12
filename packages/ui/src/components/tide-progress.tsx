import { useCallback, useEffect, useRef, useState } from "react";
import { cn } from "../lib/cn";

/**
 * A circular progress indicator with a water-wave fill.
 *
 * Adapted from UI Moments' "Tide Progress" (guanmo-ai/ui-moments, MIT): a
 * circle fills with a liquid surface that sloshes and settles. Two wave layers
 * (front accent + back translucent) move at different speeds for depth. The
 * percentage label sits centred and inverts colour above/below the waterline.
 *
 * Physics: a spring (stiffness 46, damping 10.5) drives the level toward the
 * target; velocity feeds into wave amplitude and tilt for a natural feel.
 */
export interface TideProgressProps {
	value: number;
	size?: number;
	className?: string;
}

const clamp = (v: number, lo: number, hi: number): number =>
	Math.min(hi, Math.max(lo, Number.isFinite(v) ? v : lo));

const prefersReducedMotion = (): boolean =>
	typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export function TideProgress({ value, size = 116, className }: TideProgressProps) {
	const canvasRef = useRef<HTMLCanvasElement>(null);
	const stateRef = useRef({
		target: clamp(value, 0, 1),
		level: clamp(value, 0, 1),
		velocity: 0,
		slosh: 0.02,
		phase: 0,
	});
	const frameRef = useRef(0);
	const lastRef = useRef(0);
	const [label, setLabel] = useState(`${Math.round(clamp(value, 0, 1) * 100)}%`);

	useEffect(() => {
		stateRef.current.target = clamp(value, 0, 1);
		setLabel(`${Math.round(clamp(value, 0, 1) * 100)}%`);
	}, [value]);

	const draw = useCallback(() => {
		const canvas = canvasRef.current;
		if (!canvas) return;
		const ctx = canvas.getContext("2d");
		if (!ctx) return;

		const ratio = Math.min(devicePixelRatio || 1, 2);
		const displaySize = canvas.clientWidth;
		if (canvas.width !== Math.round(displaySize * ratio)) {
			canvas.width = Math.round(displaySize * ratio);
			canvas.height = Math.round(displaySize * ratio);
		}

		const s = displaySize;
		const { level, slosh, phase, velocity } = stateRef.current;
		const amplitude = level <= 0.002 || level >= 0.998 ? 0 : slosh;
		const tilt = clamp(velocity * 0.5, -0.25, 0.25);

		ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
		ctx.clearRect(0, 0, s, s);

		const style = getComputedStyle(canvas);
		const accent = style.getPropertyValue("--tide-accent").trim() || "currentColor";
		const accentSoft = style.getPropertyValue("--tide-accent-soft").trim() || "currentColor";
		const ink = style.getPropertyValue("--tide-ink").trim() || "currentColor";
		const onAccent = style.getPropertyValue("--tide-on-accent").trim() || "currentColor";

		const base = s * (1 - level);
		const font = `650 ${Math.round(s * 0.2)}px system-ui, sans-serif`;

		const surface = (offset: number, amp: number, t: number): void => {
			ctx.beginPath();
			ctx.moveTo(0, s);
			for (let x = 0; x <= s; x += 2) {
				const tX = x / s;
				ctx.lineTo(
					x,
					base + Math.sin(tX * Math.PI * 2.2 + phase + offset) * amp * s + (tX - 0.5) * t * s,
				);
			}
			ctx.lineTo(s, s);
			ctx.closePath();
		};

		const textLabel = (color: string): void => {
			ctx.fillStyle = color;
			ctx.font = font;
			ctx.textAlign = "center";
			ctx.textBaseline = "middle";
			ctx.fillText(label, s / 2, s / 2 + 1);
		};

		surface(1.6, amplitude * 0.8, -tilt * 0.6);
		ctx.fillStyle = accentSoft;
		ctx.fill();
		textLabel(ink);

		ctx.save();
		surface(0, amplitude, tilt);
		ctx.fillStyle = accent;
		ctx.fill();
		ctx.clip();
		textLabel(onAccent);
		ctx.restore();
	}, [label]);

	useEffect(() => {
		const step = (now: number): void => {
			const dt = Math.min(0.034, (now - lastRef.current) / 1000 || 0.016);
			lastRef.current = now;
			const st = stateRef.current;
			const acceleration = 46 * (st.target - st.level) - 10.5 * st.velocity;
			st.velocity += acceleration * dt;
			st.level = clamp(st.level + st.velocity * dt, 0, 1);
			st.slosh +=
				(0.016 + Math.min(0.09, Math.abs(st.velocity) * 0.22) - st.slosh) * Math.min(1, dt * 3.2);
			st.phase += dt * (2.2 + Math.abs(st.velocity) * 6);
			draw();
			frameRef.current = requestAnimationFrame(step);
		};

		if (prefersReducedMotion()) {
			stateRef.current.level = stateRef.current.target;
			stateRef.current.velocity = 0;
			draw();
			return;
		}

		lastRef.current = performance.now();
		frameRef.current = requestAnimationFrame(step);
		return () => cancelAnimationFrame(frameRef.current);
	}, [draw]);

	useEffect(() => {
		const canvas = canvasRef.current;
		if (!canvas) return;
		const observer = new ResizeObserver(() => draw());
		observer.observe(canvas);
		return () => observer.disconnect();
	}, [draw]);

	return (
		<span
			className={cn(
				"minds-tide relative inline-block rounded-full border border-border",
				className,
			)}
			style={{
				width: size,
				height: size,
				overflow: "hidden",
			}}
			role="progressbar"
			aria-valuemin={0}
			aria-valuemax={100}
			aria-valuenow={Math.round(clamp(value, 0, 1) * 100)}
			aria-label={`进度 ${label}`}
		>
			<canvas ref={canvasRef} className="block size-full" />
		</span>
	);
}
