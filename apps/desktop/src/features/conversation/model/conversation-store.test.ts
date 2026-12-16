import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useExpressionStore } from "../../expression/model/expression.store";
import { useConversationStore } from "./conversation-store";
import {
	deferred,
	FakeHandle,
	port,
	readySnapshot,
	session,
	settle,
} from "./conversation-store.fixture";
import { setRuntimePort } from "./runtime-port";

const WATCHDOG_MS = 10_000;

beforeEach(async () => {
	vi.useFakeTimers();
	await useConversationStore.getState().close();
	setRuntimePort(null);
});

afterEach(() => {
	vi.useRealTimers();
});

describe("a session that never reports a binding", () => {
	it("is recovered from the host's own state", async () => {
		const handle = new FakeHandle();
		setRuntimePort(port({ open: async () => handle, snapshot: async () => readySnapshot }));

		await useConversationStore.getState().open(session("s1"), "omp");
		await settle();
		expect(useConversationStore.getState().phase).toBe("opening");

		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);
		const state = useConversationStore.getState();
		expect(state.phase).toBe("ready");
		expect(state.cwd).toBe("/repo");
		expect(state.sessionTitle).toBe("任务");
		expect(state.model).toMatchObject({ modelId: "model" });
	});

	it("is reported when the host holds no such session", async () => {
		setRuntimePort(port({ snapshot: async () => null }));

		await useConversationStore.getState().open(session("s1"), "omp");
		await settle();
		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);

		const state = useConversationStore.getState();
		expect(state.phase).toBe("failed");
		expect(state.error).toContain("重新打开");
	});

	it("is reported when the engine started but never bound", async () => {
		setRuntimePort(
			port({ snapshot: async () => ({ ...readySnapshot, status: "starting", cwd: null }) }),
		);

		await useConversationStore.getState().open(session("s1"), "omp");
		await settle();
		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);

		expect(useConversationStore.getState().phase).toBe("failed");
	});

	it("is left alone once the stream has moved on", async () => {
		const handle = new FakeHandle();
		setRuntimePort(port({ open: async () => handle, snapshot: async () => null }));

		await useConversationStore.getState().open(session("s1"), "omp");
		await settle();
		handle.push({
			seq: 1,
			events: [{ type: "bound", session: { sessionId: "s1", cwd: "/repo", title: "任务" } }],
		});
		await settle();
		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);

		expect(useConversationStore.getState().phase).toBe("ready");
		expect(useConversationStore.getState().error).toBeNull();
	});
});

describe("taking a session back", () => {
	it("uses the state the host reports instead of waiting for an event", async () => {
		const refused = Object.assign(new Error("already open"), { code: "session-already-open" });
		setRuntimePort(
			port({
				open: async () => {
					throw refused;
				},
				reattach: async () => new FakeHandle(readySnapshot),
			}),
		);

		await useConversationStore.getState().open(session("s1"), "omp");
		await settle();

		const state = useConversationStore.getState();
		expect(state.phase).toBe("ready");
		expect(state.cwd).toBe("/repo");
		expect(state.model).toMatchObject({ modelId: "model" });
	});

	it("reports a session the host has already stopped", async () => {
		const refused = Object.assign(new Error("already open"), { code: "session-already-open" });
		setRuntimePort(
			port({
				open: async () => {
					throw refused;
				},
				reattach: async () => new FakeHandle({ ...readySnapshot, status: "stopped" }),
			}),
		);

		await useConversationStore.getState().open(session("s1"), "omp");
		await settle();

		expect(useConversationStore.getState().phase).toBe("failed");
	});
});

describe("switching sessions", () => {
	it.each(["success", "failure"])("ignores a late reattach %s after switching", async (outcome) => {
		const { promise, resolve, reject } = deferred<FakeHandle>();
		const reattach = vi.fn(() => promise);
		const old = new FakeHandle(readySnapshot);
		const close = vi.spyOn(old, "close");
		const next = new FakeHandle();
		setRuntimePort(
			port({
				open: async ({ sessionId }) => {
					if (sessionId === "s1") {
						throw Object.assign(new Error("already open"), { code: "session-already-open" });
					}
					return next;
				},
				reattach,
			}),
		);
		const store = useConversationStore.getState;
		await store().open(session("s1"), "omp");
		await settle();
		expect(reattach).toHaveBeenCalledOnce();
		const oldCallbacks = store();
		await store().switchTo(session("s2"), "omp");
		next.push({ seq: 1, events: [{ type: "bound", session: session("s2") }] });
		await settle();
		if (outcome === "success") resolve(old);
		else reject(new Error("obsolete error"));
		// A background session keeps its connection; switching away no longer closes it.
		await oldCallbacks.send("old");
		await oldCallbacks.abort();
		await oldCallbacks.retry();
		await settle();
		expect(close).not.toHaveBeenCalled();
		expect(next.submitted).toEqual([]);
		expect(store()).toMatchObject({ sessionId: "s2", phase: "ready", error: null, messages: [] });
	});

	it("does not reopen a session that was closed before its handle arrived", async () => {
		const { promise: opening, resolve } = deferred<FakeHandle>();
		const old = new FakeHandle();
		const close = vi.spyOn(old, "close");
		setRuntimePort(port({ open: () => opening }));
		const store = useConversationStore.getState;
		await store().open(session("pending"), "omp");
		const send = store().send("only for pending");
		await store().close();
		resolve(old);
		await send;
		await settle();
		expect(close).toHaveBeenCalledOnce();
		expect(old.submitted).toEqual([]);
		expect(store()).toMatchObject({ sessionId: null, phase: "idle", error: null, messages: [] });
	});

	it("keeps both watchdogs when A is selected again before its snapshot returns", async () => {
		const { promise: pending, resolve } = deferred<typeof readySnapshot>();
		const snapshot = vi.fn().mockReturnValueOnce(pending).mockResolvedValueOnce(null);
		setRuntimePort(port({ snapshot }));
		const store = useConversationStore.getState;
		await store().open(session("s1"), "omp");
		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);
		await store().switchTo(session("s2"), "omp");
		await store().switchTo(session("s1"), "omp");
		// The pool kept s1's opening in the background; both watchdogs run independently.
		resolve(readySnapshot);
		await settle();
		expect(store()).toMatchObject({ sessionId: "s1", phase: "ready", cwd: "/repo" });
		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);
		expect(store().phase).toBe("ready");
		expect(snapshot).toHaveBeenCalledTimes(2);
		expect(snapshot).toHaveBeenCalledWith("s2");
	});

	it("keeps a replaced session's frames and watchdog out of the new one", async () => {
		const first = new FakeHandle();
		const second = new FakeHandle();
		let opened = 0;
		setRuntimePort(
			port({
				open: async () => {
					opened += 1;
					return opened === 1 ? first : second;
				},
				snapshot: async () => null,
			}),
		);

		await useConversationStore.getState().open(session("a"), "omp");
		await settle();
		await useConversationStore.getState().switchTo(session("b"), "omp");
		await settle();

		second.push({
			seq: 1,
			events: [{ type: "bound", session: { sessionId: "b", cwd: "/b", title: "B" } }],
		});
		await settle();
		// A is in the background: its frames must not leak into B's on-screen state.
		first.push({
			seq: 1,
			events: [{ type: "bound", session: { sessionId: "a", cwd: "/a", title: "A" } }],
		});
		await settle();
		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);

		const state = useConversationStore.getState();
		expect(state.sessionId).toBe("b");
		expect(state.phase).toBe("ready");
		expect(state.cwd).toBe("/b");
		expect(state.error).toBeNull();
	});
});

it("does not stay busy when a live stream ends without a terminal event", async () => {
	const handle = new FakeHandle(readySnapshot);
	setRuntimePort(port({ open: async () => handle }));
	const store = useConversationStore.getState;
	await store().open(session("s1"), "omp");
	await settle();
	handle.push({ seq: 1, events: [{ type: "turn-started", turnId: "t" }] });
	await settle();
	expect(store().phase).toBe("streaming");
	await handle.close();
	await settle();
	expect(store()).toMatchObject({ phase: "failed", currentTurnId: null });
});

it("drops the previous expression immediately and opens an unassigned session without a cwd", async () => {
	const first = new FakeHandle(readySnapshot);
	const open = vi.fn().mockResolvedValueOnce(first).mockResolvedValueOnce(new FakeHandle());
	setRuntimePort(port({ open }));
	const store = useConversationStore.getState;
	await store().open(session(readySnapshot.sessionId), "omp");
	await settle();
	first.push({
		seq: 1,
		events: [
			{ type: "turn-started", turnId: "t" },
			{
				type: "ui-requested",
				request: {
					kind: "confirm",
					requestId: "confirm",
					title: "继续吗？",
					message: null,
					timeoutMs: null,
				},
			},
		],
	});
	await settle();
	const baseline = useExpressionStore.getInitialState().active.expression;
	expect(useExpressionStore.getState().active.expression).toBe("attention");
	await store().switchTo({ ...session("no-path"), cwd: " " }, "omp");
	await settle();
	expect(useExpressionStore.getState().active.expression).toBe(baseline);
	expect(store().cwd).toBeNull();
	expect(open).toHaveBeenLastCalledWith(expect.objectContaining({ cwd: null }), "omp");
});

it("shows the wait before a turn starts and recovers a prompt refused before it ran", async () => {
	const handle = new FakeHandle(readySnapshot);
	setRuntimePort(port({ open: async () => handle }));
	const store = useConversationStore.getState;
	await store().open(session(readySnapshot.sessionId), "omp");
	await settle();
	await store().send("查看文件");
	expect(store()).toMatchObject({ phase: "streaming", currentTurnId: null, lastTurnStatus: null });
	const refusal = {
		type: "notice",
		notice: { level: "error", message: "无法开始", code: "runtime.command-rejected" },
	} as const;
	handle.push({ seq: 1, events: [refusal] });
	await settle();
	expect(store()).toMatchObject({ phase: "settled", lastTurnStatus: "failed" });
	await store().send("/help");
	expect(store().phase).toBe("settled");
	await store().send("再次查看");
	handle.push({ seq: 2, events: [{ type: "turn-started", turnId: "t" }, refusal] });
	await settle();
	expect(store()).toMatchObject({ phase: "streaming", currentTurnId: "t" });
});
