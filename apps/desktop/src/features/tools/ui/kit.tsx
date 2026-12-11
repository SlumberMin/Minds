import type { ReactNode } from "react";

/**
 * Shared visual primitives for the tools workspace.
 *
 * Every sub-view used to hand-roll its own header, stat tile and badge, so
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
		<header className="flex items-start justify-between gap-4">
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
		<div className="mx-auto flex w-full max-w-5xl flex-col gap-5 px-6 py-5 minds-enter">
			{children}
		</div>
	);
}

export function StatCard({
	label,
	value,
	hint,
	icon,
	tone = "default",
}: {
	label: string;
	value: ReactNode;
	hint?: string;
	icon?: ReactNode;
	tone?: "default" | "danger";
}) {
	const danger = tone === "danger";
	return (
		<div className="flex flex-col gap-2 rounded-xl border bg-card p-3.5 shadow-sm transition-colors hover:border-ring/40">
			<div className="flex items-center justify-between text-muted-foreground">
				<span className="text-2xs font-medium uppercase tracking-wide">{label}</span>
				{icon && <span className={danger ? "text-destructive" : ""}>{icon}</span>}
			</div>
			<span
				className={`text-2xl font-semibold tabular-nums tracking-tight ${danger ? "text-destructive" : ""}`}
			>
				{value}
			</span>
			{hint && <span className="text-2xs text-muted-foreground">{hint}</span>}
		</div>
	);
}

export type BadgeTone = "neutral" | "muted" | "danger" | "primary";

const BADGE_TONES: Record<BadgeTone, string> = {
	neutral: "bg-accent text-foreground border-border",
	muted: "bg-muted text-muted-foreground border-transparent",
	danger: "bg-destructive/10 text-destructive border-destructive/20",
	primary: "bg-primary/10 text-primary border-primary/20",
};

export function Badge({ tone = "neutral", children }: { tone?: BadgeTone; children: ReactNode }) {
	return (
		<span
			className={`inline-flex shrink-0 items-center gap-1 rounded-full border px-2 py-px text-2xs font-medium ${BADGE_TONES[tone]}`}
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
		<section className="flex flex-col gap-3 rounded-xl border bg-card p-4 shadow-sm">
			<div className="flex items-center justify-between gap-2">
				<h3 className="flex items-center gap-2 text-xs font-semibold text-muted-foreground">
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
					<dd className="min-w-0 truncate font-medium">{item.value}</dd>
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
		<div className="flex flex-1 flex-col items-center justify-center gap-3 p-10 text-center minds-enter">
			{icon && (
				<div className="flex h-11 w-11 items-center justify-center rounded-2xl border bg-card text-muted-foreground shadow-sm">
					{icon}
				</div>
			)}
			<div className="flex flex-col gap-1">
				<p className="text-sm font-medium">{title}</p>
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
			{Array.from({ length: rows }, (_, i) => `sk-${i}`).map((key) => (
				<Skeleton key={key} className="h-14 w-full" />
			))}
		</div>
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
				className={`h-full rounded-full transition-[width] duration-500 ${tone === "danger" ? "bg-destructive" : "bg-primary"}`}
				style={{ width: `${pct}%` }}
			/>
		</div>
	);
}

export function formatMs(ms: number): string {
	if (ms < 1000) return `${ms}ms`;
	if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)}s`;
	return `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`;
}

export function formatRelative(iso: string): string {
	const diff = Date.now() - new Date(iso).getTime();
	if (Number.isNaN(diff)) return iso;
	const s = Math.round(diff / 1000);
	if (s < 60) return "刚刚";
	if (s < 3600) return `${Math.floor(s / 60)} 分钟前`;
	if (s < 86_400) return `${Math.floor(s / 3600)} 小时前`;
	return new Date(iso).toLocaleDateString("zh-CN");
}
