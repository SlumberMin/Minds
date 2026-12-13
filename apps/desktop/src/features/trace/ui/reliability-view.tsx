/**
 * Reliability dashboard (roadmap Phase 5): aggregates over the whole trace
 * database — run totals, per-tool failure counts, error categories and
 * token usage. All numbers come from the host's grouped queries; this view
 * only formats them. Empty means empty: no traces recorded yet is a state,
 * not an error.
 */
import { useEffect, useState } from "react";
import type { ReliabilitySummary } from "../../../bridge/trace";
import { traceReliability } from "../../../bridge/trace";
import "./reliability.css";

const CATEGORY_LABELS: Record<string, string> = {
	A: "参数无效",
	B: "工具不存在",
	C: "权限拒绝",
	D: "超时",
	E: "已取消",
	F: "执行失败",
	G: "依赖不可用",
	H: "模型服务失败",
	I: "环境缺失",
	J: "未知",
};

function percent(part: number, total: number): string {
	if (total <= 0) return "—";
	return `${Math.round((part / total) * 100)}%`;
}

function formatCount(value: number | null): string {
	return value === null ? "未知" : value.toLocaleString();
}

function StatTile({ label, value, hint }: { label: string; value: string; hint?: string }) {
	return (
		<div className="reliability-tile">
			<span className="reliability-tile-label">{label}</span>
			<span className="reliability-tile-value">{value}</span>
			{hint && <span className="reliability-tile-hint">{hint}</span>}
		</div>
	);
}

export function ReliabilityView() {
	const [summary, setSummary] = useState<ReliabilitySummary | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [attempt, setAttempt] = useState(0);

	useEffect(() => {
		let cancelled = false;
		if (attempt > 0) setError(null);
		traceReliability()
			.then((next) => {
				if (!cancelled) setSummary(next);
			})
			.catch((cause: unknown) => {
				if (!cancelled) {
					setError(cause instanceof Error ? cause.message : String(cause));
				}
			});
		return () => {
			cancelled = true;
		};
	}, [attempt]);

	if (error) {
		return (
			<div className="reliability-state" role="alert">
				<p>可靠性统计加载失败，{error}</p>
				<button type="button" className="trace-retry" onClick={() => setAttempt(attempt + 1)}>
					重试
				</button>
			</div>
		);
	}
	if (!summary) {
		return (
			<div className="reliability-state" aria-busy="true" role="status">
				<p>正在加载可靠性统计…</p>
			</div>
		);
	}
	return <ReliabilityReport summary={summary} />;
}

export function ReliabilityReport({ summary }: { summary: ReliabilitySummary }) {
	if (summary.tracesTotal === 0) {
		return (
			<div className="reliability-state">
				<p>还没有执行记录。运行一轮对话后，这里会显示回合状态、错误分类和用量。</p>
			</div>
		);
	}

	const missing = summary.tracesTotal - summary.tracesWithUsage;
	const running =
		summary.tracesTotal - summary.tracesCompleted - summary.tracesFailed - summary.tracesCancelled;

	return (
		<div className="reliability-view">
			<section aria-label="概览" className="reliability-section">
				<h3 className="reliability-heading">概览</h3>
				<div className="reliability-tiles">
					<StatTile
						label="全部回合"
						value={formatCount(summary.tracesTotal)}
						hint={running > 0 ? `进行中 ${formatCount(running)}` : undefined}
					/>
					<StatTile label="已完成" value={formatCount(summary.tracesCompleted)} />
					<StatTile label="已取消" value={formatCount(summary.tracesCancelled)} />
					<StatTile label="失败" value={formatCount(summary.tracesFailed)} />
					<StatTile
						label="Span 错误率"
						value={percent(summary.spansError, summary.spansTotal)}
						hint={`${formatCount(summary.spansError)} / ${formatCount(summary.spansTotal)}`}
					/>
				</div>
			</section>

			<section aria-label="累计用量" className="reliability-section">
				<h3 className="reliability-heading">累计用量 · Token</h3>
				<p className="reliability-note">
					{summary.tracesWithUsage === 0 ? (
						"所有回合的用量均未知。"
					) : (
						<>
							已统计 {formatCount(summary.tracesWithUsage)} 个回合
							{missing > 0 && <>，另有 {formatCount(missing)} 个回合用量未知</>}。
						</>
					)}
					总量采用运行时上报值，缓存读写单列。
				</p>
				<div className="reliability-tiles">
					<StatTile label="已知总量" value={formatCount(summary.totalTokens)} />
					<StatTile label="输入" value={formatCount(summary.inputTokens)} />
					<StatTile label="输出" value={formatCount(summary.outputTokens)} />
					<StatTile label="缓存读取" value={formatCount(summary.cacheReadTokens)} />
					<StatTile label="缓存写入" value={formatCount(summary.cacheWriteTokens)} />
				</div>
			</section>

			<section aria-label="工具可靠性" className="reliability-section">
				<h3 className="reliability-heading">工具可靠性</h3>
				{summary.tools.length === 0 ? (
					<p className="reliability-note">尚无工具调用记录。</p>
				) : (
					<table className="reliability-table">
						<thead>
							<tr>
								<th>工具</th>
								<th>调用</th>
								<th>失败</th>
								<th>失败率</th>
							</tr>
						</thead>
						<tbody>
							{summary.tools.map((tool) => (
								<tr key={tool.toolName}>
									<td className="reliability-tool">{tool.toolName}</td>
									<td className="reliability-num">{formatCount(tool.calls)}</td>
									<td className="reliability-num">{formatCount(tool.errors)}</td>
									<td className="reliability-num">{percent(tool.errors, tool.calls)}</td>
								</tr>
							))}
						</tbody>
					</table>
				)}
			</section>

			<section aria-label="错误分类" className="reliability-section">
				<h3 className="reliability-heading">错误分类</h3>
				{summary.byCategory.length === 0 ? (
					<p className="reliability-note">没有记录到错误。</p>
				) : (
					<ul className="reliability-categories">
						{summary.byCategory.map(([code, count]) => (
							<li key={code} className="reliability-category">
								<span className="reliability-category-code">{code}</span>
								<span>{CATEGORY_LABELS[code] ?? "未知"}</span>
								<span className="reliability-category-count">{formatCount(count)}</span>
							</li>
						))}
					</ul>
				)}
			</section>
		</div>
	);
}
