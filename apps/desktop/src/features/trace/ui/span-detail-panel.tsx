import { useState } from "react";
import type { RecoveryAction, SpanData } from "../../../bridge/trace";
import { ERRORS, localTime, stepName } from "../model/trace-display";
import "./span-detail.css";

const RECOVERY: Record<RecoveryAction, string> = {
	none: "无",
	retry: "自动重试",
	"corrected-arguments": "修正输入后重试",
	"repaired-environment": "修复环境后重试",
	"approved-after-denial": "获得允许后执行",
	"escalated-to-user": "已转交给你处理",
};

function DataBlock({ label, value }: { label: string; value: unknown }) {
	if (value === null || value === undefined) return null;
	return (
		<div>
			<p className="mb-1 text-muted-foreground">{label}</p>
			<pre>{typeof value === "string" ? value : JSON.stringify(value, null, 2)}</pre>
		</div>
	);
}

export function SpanDetailPanel({ span }: { span: SpanData }) {
	const [technical, setTechnical] = useState(false);
	const { input, output, error } = span;
	const recovery = error?.recoveryAction ?? span.recoveryAction;
	const category = error?.category ?? span.errorCategory;
	return (
		<div className="span-detail">
			<p>
				{stepName(span)}，开始于 {localTime(span.startedAt)}
			</p>
			{(span.kind.kind === "tool" || span.kind.kind === "approval") && span.kind.toolName && (
				<p className="text-muted-foreground">
					工具名称　<code>{span.kind.toolName}</code>
				</p>
			)}
			{category && <p className="text-destructive">{ERRORS[category]}</p>}
			{error?.message && <DataBlock label="错误信息" value={error.message} />}
			{recovery && recovery !== "none" && <p>后续处理　{RECOVERY[recovery]}</p>}
			{input && (
				<DataBlock
					label={input.source === "ref" ? "输入内容的引用" : "输入内容"}
					value={input.value}
				/>
			)}
			{output && (
				<DataBlock
					label={output.source === "ref" ? "输出内容的引用" : "输出内容"}
					value={output.value}
				/>
			)}
			{!input && !output && !error && (
				<p className="text-muted-foreground">这一步没有记录输入或输出。</p>
			)}
			<details onToggle={(event) => setTechnical(event.currentTarget.open)}>
				<summary>技术详情</summary>
				{technical && (
					<div className="flex flex-col gap-2">
						<dl className="trace-facts">
							<dt>步骤名称</dt>
							<dd>{span.name}</dd>
							<dt>步骤编号</dt>
							<dd>{span.id}</dd>
							{span.parentId && (
								<>
									<dt>上级步骤</dt>
									<dd>{span.parentId}</dd>
								</>
							)}
							{span.finishedAt !== null && (
								<>
									<dt>结束时间</dt>
									<dd>{localTime(span.finishedAt)}</dd>
								</>
							)}
							{error && (
								<>
									<dt>错误类型</dt>
									<dd>{error.kind}</dd>
								</>
							)}
						</dl>
						<DataBlock label="步骤属性" value={span.kind} />
						{span.events.length > 0 && <DataBlock label="相关事件" value={span.events} />}
					</div>
				)}
			</details>
		</div>
	);
}
