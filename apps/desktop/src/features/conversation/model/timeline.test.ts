import type { RuntimeEvent } from "@minds/runtime-contract";
import { describe, expect, it } from "vitest";
import {
	type ConversationState,
	initialConversationState,
	reduceConversation,
} from "./conversation-state";
import { buildTimeline, isGroupable, orderItems } from "./timeline";
import type { ToolCallEntry } from "./tool-call-state";

function replay(events: RuntimeEvent[], state: ConversationState = initialConversationState) {
	return events.reduce((current, event) => reduceConversation(current, event), state);
}

function call(overrides: Partial<ToolCallEntry> & { id: string; seq: number }): ToolCallEntry {
	return {
		tool: "read",
		phase: "finished",
		output: "",
		exitCode: 0,
		error: null,
		input: null,
		startedAt: 100,
		finishedAt: 300,
		turnId: "t1",
		pendingRequestId: null,
		retryCount: 0,
		lastActivityAt: 300,
		...overrides,
	};
}

describe("ordering", () => {
	it("puts messages and tool calls back into one stream", () => {
		const state = replay([
			{ type: "turn-started", turnId: "t1" },
			{ type: "message-updated", messageId: "m1", role: "user", patch: { appendText: "读一下" } },
			{ type: "tool-call", event: { callId: "c1", phase: "started", tool: "read" } },
			{ type: "tool-call", event: { callId: "c1", phase: "finished", tool: "read", exitCode: 0 } },
			{
				type: "message-updated",
				messageId: "m2",
				role: "assistant",
				patch: { appendText: "读完了", status: "complete" },
			},
		]);
		const ordered = orderItems(state.messages, state.toolCalls);
		expect(
			ordered.map((entry) => (entry.kind === "message" ? entry.message.id : entry.call.id)),
		).toEqual(["m1", "c1", "m2"]);
	});

	it("adopts an item that arrived before the turn into that turn", () => {
		// The user's own message is submitted before the runtime announces the turn.
		const state = replay([
			{ type: "message-updated", messageId: "m1", role: "user", patch: { appendText: "你好" } },
			{ type: "turn-started", turnId: "t1" },
		]);
		expect(state.messages[0]?.turnId).toBe("t1");
		const [block] = buildTimeline(state.messages, state.toolCalls, state.turns);
		expect(block?.turn?.id).toBe("t1");
		expect(block?.number).toBe(1);
	});

	it("keeps items the runtime never placed in their own headerless block", () => {
		const state = replay([
			{ type: "message-updated", messageId: "m1", role: "user", patch: { appendText: "孤立" } },
		]);
		const [block] = buildTimeline(state.messages, state.toolCalls, state.turns);
		expect(block?.turn).toBeNull();
		expect(block?.number).toBe(0);
	});
});

describe("turn blocks", () => {
	it("separates questions in history before and after one turn adopts them", () => {
		const history = replay([
			{ type: "message-updated", messageId: "q1", role: "user", patch: { appendText: "一" } },
			{ type: "tool-call", event: { callId: "read1", phase: "finished", tool: "read" } },
			{
				type: "message-updated",
				messageId: "a1",
				role: "assistant",
				patch: { appendText: "答一" },
			},
			{ type: "message-updated", messageId: "q2", role: "user", patch: { appendText: "二" } },
		]);
		const before = buildTimeline(history.messages, history.toolCalls, history.turns);
		expect(before.map((block) => block.items.length)).toEqual([3, 1]);
		const live = replay([{ type: "turn-started", turnId: "t" }], history);
		const after = buildTimeline(live.messages, live.toolCalls, live.turns);
		expect(after.map((block) => block.key)).toEqual(before.map((block) => block.key));
		expect(after.map((block) => block.turn?.id)).toEqual([undefined, "t"]);
	});

	it("numbers turns by the order the runtime started them", () => {
		const state = replay([
			{ type: "turn-started", turnId: "t1" },
			{ type: "message-updated", messageId: "m1", role: "user", patch: { appendText: "一" } },
			{ type: "turn-yielded", turnId: "t1", status: "completed", usage: null },
			{ type: "turn-started", turnId: "t2" },
			{ type: "message-updated", messageId: "m2", role: "user", patch: { appendText: "二" } },
		]);
		const blocks = buildTimeline(state.messages, state.toolCalls, state.turns);
		expect(blocks.map((block) => block.number)).toEqual([1, 2]);
		expect(blocks[0]?.turn?.status).toBe("completed");
		expect(blocks[1]?.turn?.status).toBeNull();
	});

	it("records what the runtime reported about a finished turn", () => {
		const state = replay([
			{ type: "turn-started", turnId: "t1" },
			{ type: "message-updated", messageId: "m1", role: "user", patch: { appendText: "一" } },
			{
				type: "turn-yielded",
				turnId: "t1",
				status: "completed",
				usage: {
					inputTokens: 10,
					outputTokens: 20,
					cacheReadTokens: 0,
					cacheWriteTokens: 0,
					totalTokens: 30,
					cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0.5 },
				},
			},
		]);
		const [block] = buildTimeline(state.messages, state.toolCalls, state.turns);
		expect(block?.turn?.usage).toMatchObject({ totalTokens: 30, cost: 0.5 });
	});
});

describe("tool grouping", () => {
	it("folds consecutive finished calls of one tool into a row", () => {
		const blocks = buildTimeline(
			[],
			[
				call({ id: "c1", seq: 1, startedAt: 0, finishedAt: 100 }),
				call({ id: "c2", seq: 2, startedAt: 100, finishedAt: 250 }),
			],
			[],
		);
		expect(blocks[0]?.items).toHaveLength(1);
		const item = blocks[0]?.items[0];
		expect(item?.kind).toBe("tool-group");
		if (item?.kind !== "tool-group") throw new Error("expected a group");
		expect(item.tool).toBe("read");
		expect(item.calls).toHaveLength(2);
		expect(item.durationMs).toBe(250);
	});

	it("leaves a single call as its own row", () => {
		const blocks = buildTimeline([], [call({ id: "c1", seq: 1 })], []);
		expect(blocks[0]?.items[0]?.kind).toBe("tool");
	});

	it("never folds a failed call away", () => {
		const blocks = buildTimeline(
			[],
			[
				call({ id: "c1", seq: 1 }),
				call({ id: "c2", seq: 2, exitCode: 1, error: "boom" }),
				call({ id: "c3", seq: 3 }),
			],
			[],
		);
		expect(blocks[0]?.items.map((item) => item.kind)).toEqual(["tool", "tool", "tool"]);
	});

	it("never folds a call that is still running", () => {
		const blocks = buildTimeline(
			[],
			[call({ id: "c1", seq: 1 }), call({ id: "c2", seq: 2, phase: "started", finishedAt: null })],
			[],
		);
		expect(blocks[0]?.items).toHaveLength(2);
		expect(isGroupable(call({ id: "c2", seq: 2, phase: "started", finishedAt: null }))).toBe(false);
	});

	it("does not fold across a message or a different tool", () => {
		const state = replay([
			{ type: "turn-started", turnId: "t1" },
			{ type: "tool-call", event: { callId: "c1", phase: "started", tool: "read" } },
			{ type: "tool-call", event: { callId: "c1", phase: "finished", tool: "read", exitCode: 0 } },
			{
				type: "message-updated",
				messageId: "m1",
				role: "assistant",
				patch: { appendText: "中间" },
			},
			{ type: "tool-call", event: { callId: "c2", phase: "started", tool: "read" } },
			{ type: "tool-call", event: { callId: "c2", phase: "finished", tool: "read", exitCode: 0 } },
		]);
		const blocks = buildTimeline(state.messages, state.toolCalls, state.turns);
		expect(blocks[0]?.items.map((item) => item.kind)).toEqual(["tool", "message", "tool"]);
	});

	it("leaves an unmeasured group without a duration rather than zero", () => {
		const blocks = buildTimeline(
			[],
			[
				call({ id: "c1", seq: 1, startedAt: null, finishedAt: null }),
				call({ id: "c2", seq: 2, startedAt: null, finishedAt: null }),
			],
			[],
		);
		const item = blocks[0]?.items[0];
		if (item?.kind !== "tool-group") throw new Error("expected a group");
		expect(item.durationMs).toBeNull();
	});
});
