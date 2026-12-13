import type { ConversationState } from "../../conversation/model/conversation-state";
import { actionName } from "../../conversation/model/turn-activity";

export interface TaskStatus {
	kind: "ready" | "connecting" | "running" | "waiting" | "completed" | "stopped" | "error";
	title: string;
	detail: string;
}

function activity(state: ConversationState): string {
	const turn = state.currentTurnId;
	if (turn === null) return "正在等待回复";
	for (let i = state.toolCalls.length - 1; i >= 0; i--) {
		const call = state.toolCalls[i];
		if (!call || call.turnId !== turn) break;
		if (call.phase === "started" || call.phase === "updated") return `正在${actionName(call.tool)}`;
	}
	const latest = state.messages.at(-1);
	if (latest?.turnId === turn && latest.role === "assistant" && latest.status === "streaming") {
		if (latest.text) return "正在回复";
		if (latest.reasoning) return "正在思考";
	}
	return "正在处理任务";
}

/** The expression can be transient. The title always describes the open task. */
export function taskStatus(state: ConversationState): TaskStatus {
	const request = state.pendingRequests[0];
	if (state.phase === "failed") {
		if (state.stopReason === "shutdown") {
			return { kind: "stopped", title: "引擎已关闭", detail: "请重新打开对话" };
		}
		return {
			kind: "error",
			title: state.stopReason === "crashed" ? "引擎意外退出" : "连接失败",
			detail: "请重新打开对话",
		};
	}
	if (state.phase === "opening" || state.phase === "idle")
		return { kind: "connecting", title: "正在连接", detail: "正在准备对话" };
	if (request || state.phase === "awaiting-input") {
		const confirm = request?.kind === "approval" || request?.kind === "confirm";
		return {
			kind: "waiting",
			title: confirm ? "等你确认" : "等你回答",
			detail: request ? `查看待处理事项（${state.pendingRequests.length}）` : "等待你的操作",
		};
	}
	if (state.phase === "streaming")
		return { kind: "running", title: "运行中", detail: activity(state) };
	switch (state.lastTurnStatus) {
		case "failed":
			return { kind: "error", title: "本轮失败", detail: "可以重新发送" };
		case "aborted":
			return { kind: "stopped", title: "已停止", detail: "本轮提前结束" };
		case "completed":
			return { kind: "completed", title: "本轮已完成", detail: "可以继续提问" };
		default:
			return { kind: "ready", title: "助手就绪", detail: "" };
	}
}
