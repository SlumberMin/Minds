/**
 * Span detail panel: shows full information about a selected span.
 */

import type { ErrorCategory, RecoveryAction, SpanData, SpanKind } from "../../../bridge/trace";
import "./span-detail.css";

function kindLabel(kind: SpanKind): string {
	return kind.kind;
}

const CATEGORY_LABELS: Record<ErrorCategory, string> = {
	"invalid-arguments": "A 参数无效",
	"tool-not-found": "B 工具不存在",
	"permission-denied": "C 权限拒绝",
	timeout: "D 超时",
	cancelled: "E 已取消",
	"execution-failure": "F 执行失败",
	"dependency-unavailable": "G 依赖不可用",
	"provider-failure": "H 模型服务失败",
	"environment-missing": "I 环境缺失",
	unknown: "J 未知",
};

function categoryLabel(category: ErrorCategory): string {
	return CATEGORY_LABELS[category];
}

const RECOVERY_LABELS: Record<RecoveryAction, string> = {
	none: "无",
	retry: "自动重试",
	"corrected-arguments": "修正参数后重试",
	"repaired-environment": "修复环境后重试",
	"approved-after-denial": "批准后执行",
	"escalated-to-user": "已转交用户",
};

function recoveryLabel(action: RecoveryAction): string {
	return RECOVERY_LABELS[action];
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
					{span.error.category && (
						<div className="span-detail__row">
							<span className="span-detail__label">分类</span>
							<span className="span-detail__value">{categoryLabel(span.error.category)}</span>
						</div>
					)}
					{span.error.recoveryAction && span.error.recoveryAction !== "none" && (
						<div className="span-detail__row">
							<span className="span-detail__label">恢复</span>
							<span className="span-detail__value">{recoveryLabel(span.error.recoveryAction)}</span>
						</div>
					)}
				</div>
			)}

			{span.events.length > 0 && <JsonBlock label="Events" value={span.events} />}
		</div>
	);
}
