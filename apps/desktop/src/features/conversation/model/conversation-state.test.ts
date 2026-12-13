import type { RuntimeEvent, UiRequest } from "@minds/runtime-contract";
import { describe, expect, it } from "vitest";
import {
	type ConversationState,
	currentRequest,
	initialConversationState,
	reduceConversation,
	removeRequest,
} from "./conversation-state";

function replay(events: RuntimeEvent[], state: ConversationState = initialConversationState) {
	return events.reduce(reduceConversation, state);
}

const TEXT = (text: string): RuntimeEvent => ({
	type: "message-updated",
	messageId: "m1",
	role: "assistant",
	patch: { appendText: text },
});

const APPROVAL: UiRequest = {
	kind: "approval",
	requestId: "r1",
	title: "Allow tool: shell",
	tool: "shell",
	callId: "c1",
	choices: [
		{ id: "allow", label: "允许" },
		{ id: "deny", label: "拒绝" },
	],
	paths: [{ path: "/repo", access: "write" }],
	confidence: "exact",
};

describe("conversation reducer", () => {
	it("starts idle and becomes ready when bound", () => {
		expect(initialConversationState.phase).toBe("idle");
		const state = replay([
			{ type: "bound", session: { sessionId: "s", cwd: "/repo", title: "演示" } },
		]);
		expect(state.phase).toBe("ready");
		expect(state.sessionTitle).toBe("演示");
	});

	it("accumulates text deltas in order", () => {
		const state = replay([TEXT("你"), TEXT("好")]);
		expect(state.messages).toHaveLength(1);
		expect(state.messages[0]?.text).toBe("你好");
	});

	it("applies replacement before appending", () => {
		const state = replay([
			TEXT("draft"),
			{
				type: "message-updated",
				messageId: "m1",
				role: "assistant",
				patch: { replaceText: "final", appendText: "!" },
			},
		]);
		expect(state.messages[0]?.text).toBe("final!");
	});

	it("keeps tool calls, merging output deltas", () => {
		const state = replay([
			{
				type: "tool-call",
				event: { callId: "c1", phase: "started", tool: "shell" },
			},
			{
				type: "tool-call",
				event: { callId: "c1", phase: "updated", tool: "shell", output: "line 1\n" },
			},
			{
				type: "tool-call",
				event: { callId: "c1", phase: "finished", tool: "shell", output: "done", exitCode: 0 },
			},
		]);
		expect(state.toolCalls).toHaveLength(1);
		expect(state.toolCalls[0]).toMatchObject({ phase: "finished", output: "done", exitCode: 0 });
	});

	it("queues UI requests and returns to streaming after the answer", () => {
		const state = replay([{ type: "ui-requested", request: APPROVAL }]);
		expect(state.phase).toBe("awaiting-input");
		expect(state.pendingRequests).toHaveLength(1);

		const answered = removeRequest(state, "r1");
		expect(answered.pendingRequests).toHaveLength(0);
		expect(answered.phase).toBe("streaming");
	});

	it("ignores a duplicated UI request instead of queueing it twice", () => {
		const state = replay([
			{ type: "ui-requested", request: APPROVAL },
			{ type: "ui-requested", request: APPROVAL },
		]);
		expect(state.pendingRequests).toHaveLength(1);
	});

	it("reaches settled after a completed turn", () => {
		const state = replay([
			{ type: "turn-started", turnId: "t1" },
			{ type: "turn-yielded", turnId: "t1", status: "completed", usage: null },
			{ type: "session-settled" },
		]);
		expect(state.phase).toBe("settled");
		expect(state.lastTurnStatus).toBe("completed");
	});

	it("stays awaiting-input when the turn yields with a pending request", () => {
		const state = replay([
			{ type: "ui-requested", request: APPROVAL },
			{ type: "turn-yielded", turnId: "t1", status: "aborted", usage: null },
		]);
		expect(state.phase).toBe("awaiting-input");
	});

	it("marks a crash as failed and records the stop reason", () => {
		const state = replay([
			{ type: "turn-started", turnId: "t1" },
			{ type: "stopped", reason: "crashed" },
		]);
		expect(state.phase).toBe("failed");
		expect(state.stopReason).toBe("crashed");
	});

	it("turns unknown frames into visible, non-fatal notices", () => {
		const state = replay([{ type: "unknown", wireType: "mystery", payload: { x: 1 } }]);
		expect(state.phase).toBe("idle");
		expect(state.notices).toHaveLength(1);
		expect(state.notices[0]?.message).toContain("mystery");
	});
});

describe("request queue", () => {
	const FIRST: UiRequest = {
		kind: "confirm",
		requestId: "r1",
		title: "第一件事",
		message: null,
		timeoutMs: null,
	};
	const SECOND: UiRequest = {
		kind: "confirm",
		requestId: "r2",
		title: "第二件事",
		message: null,
		timeoutMs: null,
	};

	it("keeps both requests and shows the first", () => {
		const state = replay([
			{ type: "ui-requested", request: FIRST },
			{ type: "ui-requested", request: SECOND },
		]);
		expect(state.pendingRequests.map((request) => request.requestId)).toEqual(["r1", "r2"]);
		expect(currentRequest(state)?.requestId).toBe("r1");
	});

	it("advances to the next request when one is answered", () => {
		let state = replay([
			{ type: "ui-requested", request: FIRST },
			{ type: "ui-requested", request: SECOND },
		]);
		state = removeRequest(state, "r1");
		expect(currentRequest(state)?.requestId).toBe("r2");
		// Still busy: another request is waiting.
		expect(state.phase).toBe("awaiting-input");
	});

	it("returns to streaming only when the queue is empty", () => {
		let state = replay([
			{ type: "ui-requested", request: FIRST },
			{ type: "ui-requested", request: SECOND },
		]);
		state = removeRequest(state, "r1");
		state = removeRequest(state, "r2");
		expect(state.pendingRequests).toHaveLength(0);
		expect(state.phase).toBe("streaming");
	});
});

describe("subagents", () => {
	const started: RuntimeEvent = {
		type: "subagent",
		event: {
			subagentId: "s1",
			phase: "started",
			title: "审核改动",
			status: "running",
		},
	};

	it("adds a subagent when it starts", () => {
		const state = reduceConversation(initialConversationState, started);
		expect(state.subagents).toHaveLength(1);
		expect(state.subagents[0]).toMatchObject({ id: "s1", title: "审核改动", finished: false });
	});

	// Updated and finished events can arrive after a reconnect that dropped the
	// start, so a missing entry must be created rather than ignored.
	it("creates an entry for an update it never saw start", () => {
		const state = reduceConversation(initialConversationState, {
			type: "subagent",
			event: { subagentId: "s2", phase: "updated", title: null, status: "thinking" },
		});
		expect(state.subagents).toHaveLength(1);
		expect(state.subagents[0]?.status).toBe("thinking");
	});

	it("keeps the title when a later event omits it", () => {
		let state = reduceConversation(initialConversationState, started);
		state = reduceConversation(state, {
			type: "subagent",
			event: { subagentId: "s1", phase: "updated", title: null, status: "writing" },
		});
		expect(state.subagents).toHaveLength(1);
		expect(state.subagents[0]?.title).toBe("审核改动");
		expect(state.subagents[0]?.status).toBe("writing");
	});

	// Finishing is one-way: a late update must not resurrect a done agent.
	it("does not un-finish a finished subagent", () => {
		let state = reduceConversation(initialConversationState, started);
		state = reduceConversation(state, {
			type: "subagent",
			event: { subagentId: "s1", phase: "finished", title: null, status: "done" },
		});
		state = reduceConversation(state, {
			type: "subagent",
			event: { subagentId: "s1", phase: "updated", title: null, status: "running" },
		});
		expect(state.subagents[0]?.finished).toBe(true);
	});
});

describe("message identity", () => {
	// `MessageItem` is memoised, which only helps if untouched messages keep
	// their object identity. A future `map` that rebuilds every entry would make
	// the memo silently useless — and the cost only shows up mid-stream.
	it("keeps untouched messages by reference when one updates", () => {
		let state = reduceConversation(initialConversationState, {
			type: "message-updated",
			messageId: "first",
			role: "assistant",
			patch: { replaceText: "done", status: "complete" },
		});
		state = reduceConversation(state, {
			type: "message-updated",
			messageId: "second",
			role: "assistant",
			patch: { appendText: "streaming", status: "streaming" },
		});

		const before = state.messages[0];
		const next = reduceConversation(state, {
			type: "message-updated",
			messageId: "second",
			role: "assistant",
			patch: { appendText: " more" },
		});
		expect(next.messages[0]).toBe(before);
		expect(next.messages[1]).not.toBe(state.messages[1]);
	});
});

it("retires unfinished deltas and attaches the next prompt to its own turn", () => {
	const state = replay([
		{ type: "turn-started", turnId: "first" },
		TEXT("working"),
		{ type: "turn-yielded", turnId: "first", status: "completed", usage: null },
		{
			type: "message-updated",
			messageId: "user2",
			role: "user",
			patch: { appendText: "again", status: "complete" },
		},
		{ type: "turn-started", turnId: "second" },
		{
			type: "message-updated",
			messageId: "assistant2",
			role: "assistant",
			patch: { appendText: "in progress" },
		},
	]);
	expect(state.messages.map((m) => [m.turnId, m.status])).toEqual([
		["first", "complete"],
		["second", "complete"],
		["second", "streaming"],
	]);
	const ended = replay(
		[{ type: "turn-yielded", turnId: "second", status: "failed", usage: null }],
		state,
	);
	expect(ended.messages.at(-1)?.status).toBe("error");
	expect(ended.currentTurnId).toBeNull();
});
