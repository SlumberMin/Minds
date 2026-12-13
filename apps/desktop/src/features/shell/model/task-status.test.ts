import type { RuntimeEvent } from "@minds/runtime-contract";
import { describe, expect, it } from "vitest";
import {
	initialConversationState,
	reduceConversation,
	removeRequest,
} from "../../conversation/model/conversation-state";
import { taskStatus } from "./task-status";

const start: RuntimeEvent = { type: "turn-started", turnId: "a" };
function replay(...events: RuntimeEvent[]) {
	return events.reduce(reduceConversation, initialConversationState);
}

describe("workbench task state", () => {
	it.each([
		["aborted", "stopped"],
		["completed", "completed"],
		["failed", "error"],
	] as const)("keeps %s visible even after the engine becomes idle", (status, kind) => {
		const state = replay(
			start,
			{ type: "turn-yielded", turnId: "a", status, usage: null },
			{ type: "session-settled" },
		);
		expect(state.phase).toBe("settled");
		expect(taskStatus(state).kind).toBe(kind);
		expect(taskStatus(reduceConversation(state, { type: "turn-started", turnId: "b" })).kind).toBe(
			"running",
		);
	});
	it("tells a waiting task from one reading files, and retires answered items", () => {
		const reading = replay(start, {
			type: "tool-call",
			event: { tool: "read", callId: "1", phase: "started" },
		});
		expect(taskStatus(reading).detail).toContain("读取");
		const waiting = reduceConversation(reading, {
			type: "ui-requested",
			request: {
				kind: "confirm",
				requestId: "q",
				title: "继续吗？",
				message: null,
				timeoutMs: null,
			},
		});
		expect(taskStatus(waiting).kind).toBe("waiting");
		expect(taskStatus(removeRequest(waiting, "q")).kind).toBe("running");
		const stopped = reduceConversation(waiting, { type: "stopped", reason: "crashed" });
		expect(stopped.pendingRequests).toHaveLength(0);
		expect(taskStatus(reduceConversation(stopped, { type: "session-settled" })).title).toContain(
			"意外退出",
		);
	});
	it("does not report old tool calls or a non-fatal warning as the current task", () => {
		const state = replay(
			start,
			{ type: "tool-call", event: { tool: "read", callId: "1", phase: "started" } },
			{ type: "turn-yielded", turnId: "a", status: "aborted", usage: null },
			{ type: "turn-started", turnId: "b" },
			{
				type: "notice",
				notice: { level: "warning", message: "重复", code: "stuck.identical-call" },
			},
		);
		expect(taskStatus(state)).toMatchObject({ kind: "running", detail: "正在处理任务" });
	});
});
