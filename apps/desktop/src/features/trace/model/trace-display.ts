import { isJsonValue } from "@minds/runtime-contract";
import type { ErrorCategory, SpanData, TraceSummary } from "../../../bridge/trace";
import { toolDuration, toolTarget } from "../../conversation/model/tool-target";
import { actionName } from "../../conversation/model/turn-activity";

export type RunStatus = TraceSummary["status"];
export const STATUS: Record<RunStatus, string> = {
	completed: "已完成",
	failed: "失败",
	cancelled: "已取消",
	running: "进行中",
};

export const ERRORS: Record<ErrorCategory, string> = {
	"invalid-arguments": "输入内容不符合要求",
	"tool-not-found": "找不到工具",
	"permission-denied": "没有获得权限",
	timeout: "等待超时",
	cancelled: "操作已取消",
	"execution-failure": "执行失败",
	"dependency-unavailable": "所需服务不可用",
	"provider-failure": "模型服务出错",
	"environment-missing": "缺少运行环境",
	unknown: "原因未知",
};

const NAMES: Record<SpanData["kind"]["kind"], string> = {
	agent: "处理对话",
	chain: "执行一组操作",
	generation: "生成回复",
	tool: "使用工具",
	approval: "请求确认",
	retriever: "查找资料",
	embedding: "处理检索内容",
	guardrail: "检查限制条件",
	evaluator: "评估结果",
	event: "记录事件",
};

export function toolLabel(name: string) {
	const tool = name.trim();
	const action = actionName(tool);
	return action === "使用工具" ? tool || "未命名工具" : action;
}

export function stepName({ kind }: SpanData): string {
	const action = NAMES[kind.kind];
	switch (kind.kind) {
		case "approval":
			return kind.toolName.trim() ? `请求确认 · ${toolLabel(kind.toolName)}` : action;
		case "tool":
			return toolLabel(kind.toolName);
		case "generation":
		case "embedding":
			return [action, kind.modelName.trim()].filter(Boolean).join(" ");
		case "retriever":
			return `${action}（${kind.resultCount} 条）`;
		default:
			return action;
	}
}

export function stepTarget({ kind, input }: SpanData) {
	if (kind.kind !== "tool" || input?.source !== "inline" || !isJsonValue(input.value)) return null;
	return toolTarget(input.value);
}

export function stepFailed(step: SpanData) {
	return step.status === "error" || (step.kind.kind === "tool" && step.kind.isError);
}

export function stepStatus(step: SpanData, run: RunStatus) {
	if (stepFailed(step)) return "失败";
	if (step.status === "unset") {
		if (run === "cancelled") return "已取消";
		if (run === "running" && step.finishedAt === null) return "进行中";
		return "结果未知";
	}
	if (step.kind.kind === "approval") return step.kind.approved ? "已允许" : "未允许";
	return "已完成";
}

export function countLabel(n: number | null) {
	return n === null ? "未知" : n.toLocaleString("zh-CN");
}

export function duration(start: number, end: number | null) {
	const delta = toolDuration(start, end);
	if (delta === null) return "耗时未知";
	if (delta > 0 && delta < 1000) return "不足 1 毫秒";
	if (delta < 1_000_000) return `${Math.floor(delta / 1000)} 毫秒`;
	const seconds = Math.floor(delta / 1_000_000);
	if (seconds < 60) return `${Math.floor(delta / 100_000) / 10} 秒`;
	return `${Math.floor(seconds / 60)} 分 ${seconds % 60} 秒`;
}

export function localTime(micros: number) {
	return new Date(micros / 1000).toLocaleString("zh-CN", { hour12: false });
}

export function runTitle(
	trace: Pick<TraceSummary, "title" | "id" | "sessionId">,
	titles: Map<string, string>,
) {
	const title = trace.title?.trim();
	if (title && title !== trace.id && !/^turn-\d+$/.test(title)) return title;
	return (trace.sessionId && titles.get(trace.sessionId)?.trim()) || "对话记录";
}
