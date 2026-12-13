import { Button } from "@minds/ui";
import { ChevronRight } from "lucide-react";
import { useState } from "react";
import type { TraceDetail as Detail, SpanData, TurnUsage } from "../../../bridge/trace";
import {
	countLabel,
	duration,
	ERRORS,
	localTime,
	STATUS,
	stepFailed,
	stepName,
	stepStatus,
	stepTarget,
} from "../model/trace-display";
import { useTraceStore } from "../model/trace-store";
import { SpanDetailPanel } from "./span-detail-panel";
import { ReadError, Reading } from "./trace-state";
import "./waterfall.css";

export function TurnUsageLine({ usage }: { usage: TurnUsage | null }) {
	if (usage === null) return <p>本轮用量未知</p>;
	return (
		<details>
			<summary>本轮用量 {countLabel(usage.totalTokens)}</summary>
			<div className="flex flex-wrap gap-x-4 pt-2">
				<span>输入 {countLabel(usage.inputTokens)}</span>
				<span>输出 {countLabel(usage.outputTokens)}</span>
				<span>缓存读取 {countLabel(usage.cacheReadTokens)}</span>
				<span>缓存写入 {countLabel(usage.cacheWriteTokens)}</span>
			</div>
		</details>
	);
}

function Timing({ span, trace }: { span: SpanData; trace: Detail["trace"] }) {
	if (trace.finishedAt === null || span.finishedAt === null) return null;
	const total = trace.finishedAt - trace.startedAt;
	if (
		total <= 0 ||
		span.finishedAt < span.startedAt ||
		span.startedAt < trace.startedAt ||
		span.finishedAt > trace.finishedAt
	)
		return null;
	const left = ((span.startedAt - trace.startedAt) / total) * 100;
	const width = ((span.finishedAt - span.startedAt) / total) * 100;
	return (
		<span aria-hidden="true" className="waterfall__track">
			<span style={{ left: `${left}%`, width: `${width}%` }} />
		</span>
	);
}

function RunSteps({ trace, spans }: Detail) {
	const selected = useTraceStore((s) => s.selectedSpanId);
	const select = useTraceStore((s) => s.selectSpan);
	const [issuesOnly, setIssuesOnly] = useState(false);
	const [limit, setLimit] = useState(100);
	const failures = spans.filter(stepFailed);
	const steps = issuesOnly ? failures : spans;
	return (
		<section aria-label="操作步骤" className="waterfall">
			<div className="flex flex-wrap items-center justify-between gap-2">
				<h3 className="font-medium">操作步骤（{spans.length}）</h3>
				{failures.length > 0 && (
					<Button size="sm" aria-pressed={issuesOnly} onClick={() => setIssuesOnly(!issuesOnly)}>
						{issuesOnly ? "显示全部步骤" : `只看失败的 ${failures.length} 步`}
					</Button>
				)}
			</div>
			{!spans.length ? (
				<p className="py-3 text-xs text-muted-foreground">
					这一轮没有记录具体步骤。可以回到对话查看回复。
				</p>
			) : (
				<p className="py-2 text-xs text-muted-foreground">
					按开始时间排列。展开一步，查看输入、结果和错误详情。
				</p>
			)}
			<ol>
				{steps.slice(0, limit).map((step) => {
					const open = step.id === selected;
					const failed = stepFailed(step);
					const category = step.error?.category ?? step.errorCategory;
					const target = stepTarget(step);
					return (
						<li key={step.id}>
							<button
								type="button"
								className="waterfall__row"
								aria-expanded={open}
								onClick={() => select(open ? null : step.id)}
							>
								<ChevronRight
									size={14}
									strokeWidth={1.5}
									aria-hidden="true"
									className={open ? "rotate-90" : ""}
								/>
								<span className="min-w-0">
									<span className="block truncate">{stepName(step)}</span>
									{target && (
										<span className="block truncate text-xs text-muted-foreground" title={target}>
											{target}
										</span>
									)}
									{failed && category && (
										<span className="block text-xs text-destructive">{ERRORS[category]}</span>
									)}
								</span>
								<span className="waterfall__timing">
									<Timing span={step} trace={trace} />
								</span>
								<span className={failed ? "text-destructive" : "text-muted-foreground"}>
									{stepStatus(step, trace.status)}
								</span>
								<span className="text-right text-xs text-muted-foreground tabular-nums">
									{duration(step.startedAt, step.finishedAt)}
								</span>
							</button>
							{open && <SpanDetailPanel span={step} />}
						</li>
					);
				})}
			</ol>
			{steps.length > limit && (
				<Button className="mt-3" onClick={() => setLimit(limit + 100)}>
					显示更多步骤
				</Button>
			)}
		</section>
	);
}

export function TraceDetail({ title }: { title: string }) {
	const { selectedTrace: detail, selectedTraceId, selectTrace, detailError } = useTraceStore();
	if (!detail) {
		return detailError !== null ? (
			<ReadError
				label="无法读取这轮对话的详情"
				error={detailError}
				retry={() => void selectTrace(selectedTraceId)}
			/>
		) : (
			<Reading label="正在读取详情…" />
		);
	}
	const { trace, spans, usage } = detail;
	const tools = spans.filter((s) => s.kind.kind === "tool");
	const failed = tools.filter(stepFailed).length;
	return (
		<article className="trace-detail">
			<header className="flex flex-col gap-2">
				<div className="flex flex-wrap items-center gap-3">
					<h2 className="text-lg font-semibold [overflow-wrap:anywhere]">{title}</h2>
					<span className="trace-status" data-state={trace.status}>
						{STATUS[trace.status]}
					</span>
				</div>
				<div className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground tabular-nums">
					<span>{localTime(trace.startedAt)} 开始</span>
					{trace.finishedAt !== null && <span>{duration(trace.startedAt, trace.finishedAt)}</span>}
					{tools.length > 0 && (
						<span>
							使用工具 {tools.length} 次{failed > 0 && `，其中 ${failed} 次失败`}
						</span>
					)}
				</div>
				{trace.status === "failed" && (
					<p>
						这轮对话未能完成。
						{spans.some(stepFailed)
							? "展开失败的步骤查看原因。"
							: "没有记录失败原因，请回到对话查看提示。"}
					</p>
				)}
				{trace.status === "cancelled" && <p>这轮对话已取消。已完成的操作可能仍然生效。</p>}
				{trace.status === "running" && <p>这轮对话还在进行，稍后刷新查看结果。</p>}
			</header>
			<RunSteps {...detail} />
			<footer className="flex flex-col gap-3 text-xs text-muted-foreground tabular-nums">
				<TurnUsageLine usage={usage} />
				<details>
					<summary>记录信息</summary>
					<dl className="trace-facts">
						<dt>记录编号</dt>
						<dd>{trace.id}</dd>
						{trace.sessionId && (
							<>
								<dt>对话编号</dt>
								<dd>{trace.sessionId}</dd>
							</>
						)}
						{trace.title && (
							<>
								<dt>原始标题</dt>
								<dd>{trace.title}</dd>
							</>
						)}
						{trace.finishedAt !== null && (
							<>
								<dt>结束时间</dt>
								<dd>{localTime(trace.finishedAt)}</dd>
							</>
						)}
					</dl>
				</details>
			</footer>
		</article>
	);
}
