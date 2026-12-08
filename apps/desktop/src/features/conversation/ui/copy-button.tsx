import { useEffect, useRef, useState } from "react";

/**
 * Copy to the clipboard, with the only feedback a copy needs: the label changes
 * for a moment. Kept as a component because the transcript, the tool output and
 * the diff all need the same behaviour, and three copies of a timer would drift.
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
				timer.current = window.setTimeout(() => setCopied(false), 1400);
			})
			.catch(() => setCopied(false));
	};

	return (
		<button
			type="button"
			onClick={copy}
			aria-label={label}
			className={
				className ??
				"minds-pressable rounded-md border border-border px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
			}
		>
			{copied ? "已复制" : label}
		</button>
	);
}
