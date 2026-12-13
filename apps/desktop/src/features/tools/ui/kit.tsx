import { type ReactNode, useEffect, useState } from "react";

/**
 * Shared visual primitives for the tools workspace.
 *
 * Every sub-view used to hand-roll its own header, badge and action, so
 * spacing and weight drifted per tab. These keep the rhythm consistent.
 */

export function PageHeader({
	title,
	description,
	actions,
}: {
	title: string;
	description?: string;
	actions?: ReactNode;
}) {
	return (
		<header className="flex flex-wrap items-start justify-between gap-3 [overflow-wrap:anywhere]">
			<div className="flex min-w-0 flex-col gap-0.5">
				<h2 className="text-base font-semibold tracking-tight">{title}</h2>
				{description && <p className="text-xs text-muted-foreground">{description}</p>}
			</div>
			{actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
		</header>
	);
}

export function Page({ children }: { children: ReactNode }) {
	return (
		<div className="mx-auto flex w-full min-w-0 max-w-5xl flex-col gap-5 px-6 py-5">{children}</div>
	);
}

export type BadgeTone = "neutral" | "muted" | "danger" | "primary";

const BADGE_TONES: Record<BadgeTone, string> = {
	neutral: "bg-accent text-foreground border-border",
	muted: "bg-muted text-muted-foreground border-transparent",
	danger: "bg-destructive/10 text-destructive border-destructive/20",
	primary: "bg-accent text-foreground border-transparent",
};

export function Badge({ tone = "neutral", children }: { tone?: BadgeTone; children: ReactNode }) {
	return (
		<span
			className={`inline-flex max-w-full shrink-0 items-center gap-1 rounded-md border px-1.5 py-px text-2xs font-medium [overflow-wrap:anywhere] ${BADGE_TONES[tone]}`}
		>
			{children}
		</span>
	);
}

export function Section({
	title,
	icon,
	actions,
	children,
}: {
	title: string;
	icon?: ReactNode;
	actions?: ReactNode;
	children: ReactNode;
}) {
	return (
		<section className="flex min-w-0 flex-col gap-3">
			<div className="flex flex-wrap items-center justify-between gap-2">
				<h3 className="flex items-center gap-2 text-sm font-medium">
					{icon}
					{title}
				</h3>
				{actions}
			</div>
			{children}
		</section>
	);
}

export function KeyValue({ items }: { items: { label: string; value: ReactNode }[] }) {
	return (
		<dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-xs">
			{items.map((item) => (
				<div key={item.label} className="contents">
					<dt className="text-muted-foreground">{item.label}</dt>
					<dd className="min-w-0 [overflow-wrap:anywhere]">{item.value}</dd>
				</div>
			))}
		</dl>
	);
}

export function EmptyState({
	icon,
	title,
	description,
	action,
}: {
	icon?: ReactNode;
	title: string;
	description?: string;
	action?: ReactNode;
}) {
	return (
		<div className="flex min-w-0 flex-1 flex-col items-center justify-center-safe gap-3 p-6 text-center [overflow-wrap:anywhere]">
			{icon && <div className="flex items-center justify-center text-muted-foreground">{icon}</div>}
			<div className="flex flex-col gap-1">
				<p className="text-base font-medium">{title}</p>
				{description && <p className="max-w-xs text-xs text-muted-foreground">{description}</p>}
			</div>
			{action}
		</div>
	);
}

export function Skeleton({ className = "" }: { className?: string }) {
	return <div className={`minds-skeleton rounded-md bg-muted ${className}`} />;
}

export function SkeletonList({ rows = 5 }: { rows?: number }) {
	return (
		<div role="status" className="flex flex-col gap-2 p-3" aria-busy="true" aria-label="加载中">
			<SlowNotice label="读取时间比平时长，请稍候。" />
			{Array.from({ length: rows }, (_, i) => `sk-${i}`).map((key) => (
				<Skeleton key={key} className="h-14 w-full" />
			))}
		</div>
	);
}

export function SlowNotice({ label }: { label: string }) {
	const [slow, setSlow] = useState(false);
	useEffect(() => {
		const timer = setTimeout(() => setSlow(true), 15_000);
		return () => clearTimeout(timer);
	}, []);
	return (
		<p role="status" className="text-xs text-muted-foreground empty:hidden">
			{slow ? label : null}
		</p>
	);
}

export function TechnicalDetails({
	label = "技术详情",
	value,
}: {
	label?: string;
	value: unknown;
}) {
	const [open, setOpen] = useState(false);
	return (
		<details
			className="min-w-0 text-xs text-muted-foreground"
			onToggle={(event) => setOpen(event.currentTarget.open)}
		>
			<summary>{label}</summary>
			{open && (
				<pre className="mt-2 max-h-72 overflow-auto whitespace-pre-wrap rounded-lg bg-muted p-3 font-mono text-foreground [overflow-wrap:anywhere]">
					{typeof value === "string" ? value : JSON.stringify(value, null, 2)}
				</pre>
			)}
		</details>
	);
}

export function ProgressBar({
	value,
	tone = "primary",
}: {
	value: number;
	tone?: "primary" | "danger";
}) {
	const pct = Math.max(0, Math.min(100, value));
	return (
		<div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
			<div
				className={`h-full rounded-full ${tone === "danger" ? "bg-destructive" : "bg-muted-foreground"}`}
				style={{ width: `${pct}%` }}
			/>
		</div>
	);
}

export function formatMs(ms: number): string {
	if (ms < 1000) return `${ms} 毫秒`;
	if (ms < 60_000) return `${ms / 1000} 秒`;
	return `${Math.floor(ms / 60_000)} 分 ${(ms % 60_000) / 1000} 秒`;
}
