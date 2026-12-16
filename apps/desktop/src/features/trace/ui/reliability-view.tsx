import { useEffect, useState } from "react";
import { type ReliabilitySummary, traceReliability } from "../../../bridge/trace";
import { cacheRateOf } from "../../conversation/model/usage-model";
import { countLabel, toolLabel } from "../model/trace-display";
import { readRecord } from "../model/trace-store";
import { ReadError, Reading } from "./trace-state";
import "./reliability.css";

const CATEGORY_LABELS: Record<string, string> = {
	A: "输入内容不符合要求",
	B: "找不到工具",
	C: "没有获得权限",
	D: "等待超时",
	E: "操作已取消",
	F: "执行失败",
	G: "所需服务不可用",
	H: "模型服务出错",
	I: "缺少运行环境",
	J: "原因未知",
};

function percent(part: number, total: number) {
	if (total <= 0) return "未知";
	return `${Math.round((part / total) * 100)}%`;
}

export function ReliabilityView() {
	const [summary, setSummary] = useState<ReliabilitySummary | null>(null);
	const [error, setError] = useState<string | null>(null);

	useEffect(() => {
		if (error !== null) return;
		let cancelled = false;
		readRecord(traceReliability())
			.then((next) => {
				if (!cancelled) setSummary(next);
			})
			.catch((cause: unknown) => {
				if (!cancelled) setError(cause instanceof Error ? cause.message : String(cause));
			});
		return () => {
			cancelled = true;
		};
	}, [error]);

	if (error !== null) {
		return (
			<ReadError
				label="无法读取统计数据"
				error={error}
				retry={() => {
					setError(null);
				}}
			/>
		);
	}
	if (!summary) return <Reading label="正在读取统计数据…" />;
	return <ReliabilityReport summary={summary} />;
}

function Counts({ entries }: { entries: Record<string, number | null> }) {
	return (
		<dl className="reliability-counts">
			{Object.entries(entries).map(([label, count]) => (
				<div key={label}>
					<dt>{label}</dt>
					<dd>{countLabel(count)}</dd>
				</div>
			))}
		</dl>
	);
}

export function ReliabilityReport({ summary }: { summary: ReliabilitySummary }) {
	if (!summary.tracesTotal) {
		return (
			<div className="trace-message">
				<h2>还没有可统计的对话</h2>
				<p>在对话里发一条消息，等这一轮结束后刷新，就能看到用量和运行结果。</p>
			</div>
		);
	}
	const rate = cacheRateOf(summary);
	const missing = summary.tracesTotal - summary.tracesWithUsage;
	const running =
		summary.tracesTotal - summary.tracesCompleted - summary.tracesFailed - summary.tracesCancelled;
	return (
		<div className="reliability-view">
			<section aria-label="对话结果">
				<h2>共记录 {countLabel(summary.tracesTotal)} 轮对话</h2>
				<Counts
					entries={{
						已完成: summary.tracesCompleted,
						失败: summary.tracesFailed,
						已取消: summary.tracesCancelled,
						进行中: running,
					}}
				/>
			</section>
			<section aria-label="出错原因">
				<h2>哪些步骤出了错</h2>
				{!summary.spansTotal ? (
					<p>没有记录具体步骤。</p>
				) : (
					<p>
						记录了 {countLabel(summary.spansTotal)} 个步骤，其中 {countLabel(summary.spansError)}{" "}
						步失败（{percent(summary.spansError, summary.spansTotal)}
						）。同一轮对话可能有多个步骤出错。
					</p>
				)}
				{summary.byCategory.length > 0 && (
					<Counts
						entries={Object.fromEntries(
							summary.byCategory.map(([code, count]) => [
								CATEGORY_LABELS[code] ?? "原因未知",
								count,
							]),
						)}
					/>
				)}
			</section>
			<section aria-label="累计用量">
				<h2>累计用量</h2>
				<p>
					{summary.tracesWithUsage === 0 ? (
						"所有轮次的用量均未知。"
					) : (
						<>
							已统计 {countLabel(summary.tracesWithUsage)} 轮对话
							{missing > 0 && <>，另有 {countLabel(missing)} 轮用量未知</>}。
						</>
					)}
					总量按 AI 引擎提供的数值显示。
				</p>
				<Counts
					entries={{
						已知总量: summary.totalTokens,
						输入: summary.inputTokens,
						输出: summary.outputTokens,
					}}
				/>
				<details>
					<summary>缓存用量</summary>
					<p title="缓存读取 /（输入 + 缓存读取 + 缓存写入）。未上报的缓存写入按 0 计算，命中率可能高估。">
						缓存命中率 {rate === null ? "未知" : percent(rate, 1)}
					</p>
					<Counts
						entries={{ 缓存读取: summary.cacheReadTokens, 缓存写入: summary.cacheWriteTokens }}
					/>
				</details>
			</section>
			<section aria-label="工具使用情况">
				<h2>工具使用情况</h2>
				{!summary.tools.length ? (
					<p>这些记录里还没有用过工具。</p>
				) : (
					<table>
						<thead>
							<tr>
								<th>工具</th>
								<th>使用次数</th>
								<th>失败次数</th>
								<th>失败率</th>
							</tr>
						</thead>
						<tbody>
							{summary.tools.map((tool) => (
								<tr key={tool.toolName}>
									<td title={tool.toolName}>{toolLabel(tool.toolName)}</td>
									<td>{countLabel(tool.calls)}</td>
									<td>{countLabel(tool.errors)}</td>
									<td>{percent(tool.errors, tool.calls)}</td>
								</tr>
							))}
						</tbody>
					</table>
				)}
			</section>
		</div>
	);
}
