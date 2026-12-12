import { useCallback, useEffect, useRef, useState } from "react";
import { cn } from "../lib/cn";

/**
 * A download button with a circular progress ring.
 *
 * Adapted from UI Moments' "Download Ring" (guanmo-ai/ui-moments, MIT): the
 * button starts as a pill with a download icon and label; on click it collapses
 * to a circle showing a ring that fills via stroke-dashoffset; on completion a
 * checkmark draws in, then the button resets after 1.7 s.
 */
export interface DownloadRingProps {
	progress: number | null;
	state: "idle" | "loading" | "done";
	onCancel?: () => void;
	label?: string;
	className?: string;
}

export function DownloadRing({
	progress,
	state,
	onCancel,
	label = "下载中",
	className,
}: DownloadRingProps) {
	const barRef = useRef<SVGCircleElement>(null);
	const circumference = 81.7;
	const safeProgress =
		progress !== null && Number.isFinite(progress) ? Math.min(1, Math.max(0, progress)) : progress;
	const [collapsed, setCollapsed] = useState(state !== "idle");

	useEffect(() => {
		setCollapsed(state !== "idle");
	}, [state]);

	useEffect(() => {
		if (barRef.current && state === "loading" && safeProgress !== null) {
			barRef.current.style.strokeDashoffset = String(circumference * (1 - safeProgress));
		}
	}, [safeProgress, state]);

	const handleClick = useCallback(() => {
		if (state === "loading") {
			onCancel?.();
		}
	}, [state, onCancel]);

	const pct = safeProgress !== null ? Math.round(safeProgress * 100) : 0;

	return (
		<button
			type="button"
			data-dl-state={state}
			onClick={handleClick}
			aria-label={
				state === "loading"
					? `${label} ${pct}%，点击取消`
					: state === "done"
						? "下载完成"
						: undefined
			}
			className={cn(
				"minds-dl minds-pill inline-flex items-center justify-center gap-2 rounded-full border border-border px-5 text-sm font-semibold",
				collapsed ? "size-[46px] p-0" : "",
				state === "done" ? "border-transparent" : "",
				className,
			)}
		>
			<span className="minds-dl-label">
				<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
					<path
						d="M10 3v10m0 0-4-4m4 4 4-4M4 16.5h12"
						fill="none"
						stroke="currentColor"
						strokeWidth="1.7"
						strokeLinecap="round"
						strokeLinejoin="round"
					/>
				</svg>
				{label}
			</span>
			<svg className="minds-dl-ring" viewBox="0 0 32 32" aria-hidden="true">
				<circle className="minds-dl-ring-track" cx="16" cy="16" r="13" />
				<circle ref={barRef} className="minds-dl-ring-bar" cx="16" cy="16" r="13" />
			</svg>
			<svg className="minds-dl-check-icon" viewBox="0 0 20 20" aria-hidden="true">
				<path
					d="M4.5 10.5l3.5 3.5 7.5-8"
					fill="none"
					stroke="currentColor"
					strokeWidth="2.4"
					strokeLinecap="round"
					strokeLinejoin="round"
				/>
			</svg>
			<span className="sr-only" aria-live="polite">
				{state === "loading" ? `${pct}%` : state === "done" ? "下载完成" : ""}
			</span>
		</button>
	);
}
