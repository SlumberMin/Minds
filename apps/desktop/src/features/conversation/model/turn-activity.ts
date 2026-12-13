import type { ConversationMessage, ConversationPhase } from "./conversation-state";
import { isFailedCall, type TimelineItem } from "./timeline";
import type { ToolCallEntry } from "./tool-call-state";
import { activityTarget } from "./tool-target";
import { isWriteTool } from "./turn-changes";

export type TurnPhase = Extract<ConversationPhase, "streaming" | "awaiting-input"> | null;

type ActivityRow =
	| { kind: "message"; message: ConversationMessage; folded: boolean }
	| { kind: "reasoning"; message: ConversationMessage; folded: true }
	| { kind: "tool"; call: ToolCallEntry; folded: boolean };

export function actionName(tool: string): string {
	switch (tool.toLowerCase()) {
		case "read":
		case "read_file":
			return "读取文件";
		case "search_code":
		case "grep":
		case "rg":
		case "search":
		case "ast_grep":
			return "搜索内容";
		case "find_files":
		case "glob":
		case "find":
		case "ls":
			return "查找文件";
		case "bash":
		case "shell":
		case "exec":
			return "运行命令";
		case "todo":
		case "todo_write":
		case "todowrite":
			return "更新任务清单";
		case "repo_map":
			return "查看项目结构";
		case "git_status":
			return "查看文件改动";
		case "git_diff":
			return "对比文件内容";
		case "web_search":
			return "搜索网页";
		case "fetch":
		case "web_fetch":
			return "读取网页";
		default:
			return isWriteTool(tool) ? "修改文件" : "使用工具";
	}
}

export function needsConfirmation(call: ToolCallEntry): boolean {
	return call.phase === "requires-action" || call.pendingRequestId !== null;
}

function describeAction(call: ToolCallEntry): string {
	const action = actionName(call.tool);
	const target = activityTarget(call.input) ?? (action === "使用工具" ? call.tool : null);
	const prefix = call.phase === "finished" ? "上一步 · " : "正在";
	return `${prefix}${action}${target ? ` ${target}` : ""}`;
}

/**
 * One disclosure per question. Never guess what the assistant meant from the
 * prose. Text followed by more tools is progress. Keep the last written reply
 * on screen even if a run ended without a separate closing message.
 */
export function turnActivity(items: readonly TimelineItem[], phase: TurnPhase) {
	const rows: ActivityRow[] = [];
	const counts = new Map<string, number>();
	const lastTool = items.findLastIndex((item) => item.kind !== "message");
	const lastText = items.findLastIndex(
		(item) =>
			item.kind === "message" &&
			item.message.role === "assistant" &&
			item.message.text.trim() !== "",
	);
	let running: ToolCallEntry | null = null;
	let hasProgress = false;

	for (const [index, item] of items.entries()) {
		if (item.kind === "message") {
			const { message } = item;
			if (message.role !== "assistant" || message.status === "error") {
				rows.push({ kind: "message", message, folded: false });
				continue;
			}
			if (message.reasoning.trim()) rows.push({ kind: "reasoning", message, folded: true });
			if (!message.text.trim()) continue;
			const folded = index < lastTool && (phase !== null || index !== lastText);
			if (folded) hasProgress = true;
			rows.push({ kind: "message", message, folded });
			continue;
		}

		for (const call of item.kind === "tool" ? [item.call] : item.calls) {
			const folded = !isFailedCall(call) && !needsConfirmation(call);
			rows.push({ kind: "tool", call, folded });
			if (!folded) continue;
			const name = actionName(call.tool);
			counts.set(name, (counts.get(name) ?? 0) + 1);
			if (
				call.phase !== "finished" &&
				(!running || (call.lastActivityAt ?? 0) >= (running.lastActivityAt ?? 0))
			) {
				running = call;
			}
		}
	}

	const tail = items.at(-1);
	const writing =
		phase === "streaming" &&
		tail?.kind === "message" &&
		tail.message.role === "assistant" &&
		tail.message.status === "streaming" &&
		tail.message.text.trim() !== "";
	const caretId = writing ? tail.message.id : null;
	const last = rows.at(-1);
	let current: string | null = null;
	if (phase === "streaming" && !writing) {
		if (running) current = describeAction(running);
		else if (last?.kind === "tool" && last.folded) current = describeAction(last.call);
		else if (
			last?.kind === "reasoning" ||
			(last?.kind === "message" && last.message.role === "user")
		) {
			current = "正在思考…";
		}
	}

	const first = rows.findIndex((row) => row.folded);
	const actions = Array.from(counts, ([name, count]) => `${name} ${count} 次`);
	const summary = actions.join(" · ") || (hasProgress ? "处理过程" : current ? null : "思考过程");
	return { rows, first, summary, current, caretId };
}
