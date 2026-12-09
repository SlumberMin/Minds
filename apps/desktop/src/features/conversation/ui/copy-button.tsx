import { useEffect, useRef, useState } from "react";

/**
 * Copy to the clipboard with a morphing confirmation.
 *
 * Adapted from UI Moments' "Copy Button" (guanmo-ai/ui-moments, MIT): the clip
 * icon shrinks away while a check is drawn along its stroke, and the label
 * swaps. Timings come from Minds' motion tokens, colours from theme tokens, and
 * reduced motion collapses it to an instant swap. A polite live region says
 * "已复制" for screen readers. One component because the transcript, tool
 * output and diff all need the same behaviour.
 */
export function CopyButton({
	text,
	label = "复制",
	className,
}: {
	text: string;
	label?: string;
	className?: string;
}) {
	const [copied, setCopied] = useState(false);
	const timer = useRef<number | null>(null);

	useEffect(
		() => () => {
			if (timer.current !== null) window.clearTimeout(timer.current);
		},
		[],
	);

	const copy = (): void => {
		const write = navigator.clipboard?.writeText(text);
		if (!write) return;
		void write
			.then(() => {
				setCopied(true);
				if (timer.current !== null) window.clearTimeout(timer.current);
				timer.current = window.setTimeout(() => setCopied(false), 1500);
			})
			.catch(() => setCopied(false));
	};

	return (
		<button
			type="button"
			onClick={copy}
			aria-label={label}
			data-done={copied ? "" : undefined}
			className={`minds-copy ${
				className ??
				"minds-pressable inline-flex items-center gap-1 rounded-md border border-border px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
			}`}
		>
			<span className="minds-copy-icon" aria-hidden="true">
				<svg
					aria-hidden="true"
					className="minds-copy-clip"
					viewBox="0 0 20 20"
					width="12"
					height="12"
				>
					<rect x="6.5" y="6.5" width="10" height="10" rx="2.5" />
					<path d="M13.5 6.5V5a1.5 1.5 0 0 0-1.5-1.5H5A1.5 1.5 0 0 0 3.5 5v7A1.5 1.5 0 0 0 5 13.5h1.5" />
				</svg>
				<svg
					aria-hidden="true"
					className="minds-copy-check"
					viewBox="0 0 20 20"
					width="12"
					height="12"
				>
					<path d="M4.5 10.5l3.5 3.5 7.5-8" />
				</svg>
			</span>
			<span className="minds-swap">
				<span>{label}</span>
				<span aria-hidden="true">已复制</span>
			</span>
			<span className="sr-only" aria-live="polite">
				{copied ? "已复制" : ""}
			</span>
		</button>
	);
}
