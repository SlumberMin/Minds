/**
 * Span detail panel: shows full information about a selected span.
 */

import type { SpanData, SpanKind } from "../../../bridge/trace";
import "./span-detail.css";

function kindLabel(kind: SpanKind): string {
	return kind.kind;
}

function formatDurationUs(startUs: number, endUs: number | null): string {
	if (endUs === null) return "进行中";
	const ms = (endUs - startUs) / 1000;
	if (ms < 1000) return `${ms.toFixed(0)}ms`;
	if (ms < 60_000) return `${(ms / 1000).toFixed(1)}s`;
	return `${(ms / 60_000).toFixed(1)}m`;
}

function formatTimestamp(us: number): string {
	return new Date(us / 1000).toISOString();
}

function JsonBlock({ label, value }: { label: string; value: unknown }) {
	if (value === null || value === undefined) return null;
	const json = typeof value === "string" ? value : JSON.stringify(value, null, 2);
	return (
		<div className="span-detail__block">
			<div className="span-detail__block-label">{label}</div>
			<pre className="span-detail__block-content">{json}</pre>
		</div>
	);
}

export function SpanDetailPanel({ span }: { span: SpanData }) {
	return (
		<div className="span-detail">
			<header className="span-detail__header">
				<h4>{span.name}</h4>
				<span className={`span-row__kind span-kind--${span.kind.kind}`}>
					{kindLabel(span.kind)}
				</span>
				<span className={`span-row__status span-row__status--${span.status}`}>{span.status}</span>
			</header>

			<div className="span-detail__section">
				<div className="span-detail__row">
					<span className="span-detail__label">ID</span>
					<span className="span-detail__value">{span.id}</span>
				</div>
				{span.parentId && (
					<div className="span-detail__row">
						<span className="span-detail__label">Parent</span>
						<span className="span-detail__value">{span.parentId}</span>
					</div>
				)}
				<div className="span-detail__row">
					<span className="span-detail__label">Duration</span>
					<span className="span-detail__value">
						{formatDurationUs(span.startedAt, span.finishedAt)}
					</span>
				</div>
				<div className="span-detail__row">
					<span className="span-detail__label">Started</span>
					<span className="span-detail__value">{formatTimestamp(span.startedAt)}</span>
				</div>
				{span.finishedAt && (
					<div className="span-detail__row">
						<span className="span-detail__label">Finished</span>
						<span className="span-detail__value">{formatTimestamp(span.finishedAt)}</span>
					</div>
				)}
			</div>

			<JsonBlock label="Input" value={span.input?.value} />
			<JsonBlock label="Output" value={span.output?.value} />

			{span.error && (
				<div className="span-detail__section span-detail__section--error">
					<div className="span-detail__row">
						<span className="span-detail__label">Error</span>
						<span className="span-detail__value">{span.error.kind}</span>
					</div>
					<div className="span-detail__row">
						<span className="span-detail__label">Message</span>
						<span className="span-detail__value">{span.error.message}</span>
					</div>
				</div>
			)}

			{span.events.length > 0 && <JsonBlock label="Events" value={span.events} />}
		</div>
	);
}
