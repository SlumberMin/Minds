import type { RuntimeHandle, SessionRef, UsageReport } from "@minds/runtime-contract";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { listOpenSessions, readSessionHistory, type SessionHistoryDto } from "../../../bridge";
import { useConversationStore } from "./conversation-store";
import {
	deferred,
	FakeHandle,
	port,
	ready,
	readySnapshot,
	session,
	settle,
} from "./conversation-store.fixture";
import { setRuntimePort } from "./runtime-port";

vi.mock("../../../bridge", async (importOriginal) => ({
	...(await importOriginal<typeof import("../../../bridge")>()),
	isTauriHost: true,
	readSessionHistory: vi.fn(),
	listOpenSessions: vi.fn(),
	listSessions: vi.fn(async () => []),
}));

const store = useConversationStore.getState;
const select = (id: string) => store().switchTo(session(id), "omp");
const read = vi.mocked(readSessionHistory);
const usage: UsageReport = {
	inputTokens: 10,
	outputTokens: 4,
	cacheReadTokens: 6,
	cacheWriteTokens: 2,
	totalTokens: 22,
	cost: { input: 0.1, output: 0.15, cacheRead: 0, cacheWrite: 0, total: 0.25 },
};
function disk(text: string, report: UsageReport | null = null): SessionHistoryDto {
	return {
		malformedLines: 0,
		usage: report,
		events: text
			? [
					{
						type: "message-updated",
						role: "user",
						messageId: "u",
						patch: { replaceText: text, status: "complete" },
					},
				]
			: [],
	};
}

beforeEach(() => {
	vi.useFakeTimers();
	read.mockImplementation(async (id) => disk(id));
	setRuntimePort(port({ open: async ({ sessionId }) => ready(sessionId) }));
});

afterEach(async () => {
	await store().close();
	setRuntimePort(null);
	vi.resetAllMocks();
	vi.useRealTimers();
});

describe("session selection ownership", () => {
	it.each(["A", "B"])(
		"keeps the chosen session live when %s history returns first",
		async (first) => {
			const a = deferred<SessionHistoryDto>();
			const b = deferred<SessionHistoryDto>();
			read.mockImplementation((id) => (id === "A" ? a : b).promise);
			const open = vi.fn(async ({ sessionId }: SessionRef) => ready(sessionId));
			setRuntimePort(port({ open, snapshot: async () => null }));
			// Both selections start while their histories are still pending; only the
			// newest one is on screen, and the other stays in the background pool.
			const pa = select("A");
			const pb = select("B");
			await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
			(first === "A" ? a : b).resolve(disk(first, usage));
			await settle();
			a.resolve(disk("A"));
			b.resolve(disk("B"));
			await Promise.all([pa, pb]);
			await settle();
			await vi.advanceTimersByTimeAsync(20_000);
			expect(open.mock.calls.map(([s]) => s.sessionId)).toContain("B");
			expect(open.mock.calls.map(([s]) => s.sessionId)).toContain("A");
			expect(store()).toMatchObject({
				sessionId: "B",
				phase: "ready",
				error: null,
				messages: [{ text: "B" }],
			});
		},
	);

	it("shares a concurrent open of the same target and keeps the background pool", async () => {
		const old = deferred<SessionHistoryDto>();
		read.mockReturnValueOnce(old.promise);
		const open = vi.fn(async ({ sessionId }: SessionRef) => ready(sessionId));
		setRuntimePort(port({ open }));
		const first = select("A");
		await vi.waitFor(() => expect(read).toHaveBeenCalledOnce());
		await select("B");
		await Promise.all([select("A"), store().open(session("A"), "omp")]);
		old.resolve(disk("original", usage));
		await first;
		await settle();
		// A was already opened by the first select; returning to it reuses that entry.
		expect(open.mock.calls.map(([s]) => s.sessionId)).toContain("A");
		expect(open.mock.calls.map(([s]) => s.sessionId)).toContain("B");
		expect(read).toHaveBeenCalledTimes(2);
		expect(store()).toMatchObject({
			phase: "ready",
			messages: [{ text: "original" }],
			usage: { turns: 1 },
		});
	});

	it("keeps a late handle with its own session and never sends a waiting prompt to another", async () => {
		const old = deferred<RuntimeHandle>();
		const first = new FakeHandle();
		const closed = vi.spyOn(first, "close");
		const b = ready("B");
		const next = ready("A");
		const open = vi
			.fn()
			.mockReturnValueOnce(old.promise)
			.mockResolvedValueOnce(b)
			.mockResolvedValueOnce(next);
		setRuntimePort(port({ open }));
		await select("A");
		const images = [{ source: "data:image/png;base64,YQ==", mimeType: "image/png" }];
		const pending = store().send("old", images);
		await settle();
		await select("B");
		await settle();
		expect(store().phase).toBe("ready");
		await select("A");
		// A stayed in the pool, so switching back does not open it a second time.
		expect(open).toHaveBeenCalledTimes(2);
		old.resolve(first);
		await pending;
		await settle();
		// The late handle belongs to A and was never closed or handed the third open.
		expect(closed).not.toHaveBeenCalled();
		expect(open).toHaveBeenCalledTimes(2);
		expect(first.submitted).toEqual([{ kind: "prompt", text: "old", images }]);
		expect(b.submitted).toEqual([]);
		expect(next.submitted).toEqual([]);
		expect(store().sessionId).toBe("A");
		expect(store().messages.some((m) => m.role === "user" && m.text === "old")).toBe(true);
	});

	it("keeps a late open error and an already-open fallback out of B", async () => {
		const old = deferred<RuntimeHandle>();
		const reattach = vi.fn();
		setRuntimePort(
			port({
				open: async ({ sessionId }) => (sessionId === "A" ? old.promise : ready("B")),
				reattach,
			}),
		);
		await select("A");
		await select("B");
		old.reject(Object.assign(new Error("old"), { code: "session-already-open" }));
		await settle();
		// A stays in the pool and may reattach behind the scenes; B's screen is untouched.
		expect(store()).toMatchObject({ sessionId: "B", phase: "ready", error: null });
	});

	it("does not let a retry waiting on close take B back to A", async () => {
		const closing = deferred<void>();
		const first = ready("A");
		vi.spyOn(first, "close").mockReturnValueOnce(closing.promise);
		const open = vi.fn(async ({ sessionId }: SessionRef) =>
			sessionId === "A" ? first : ready("B"),
		);
		setRuntimePort(port({ open }));
		await select("A");
		await settle();
		// A failed: only then does retry start a reconnect waiting on the old close.
		first.push({ seq: 2, events: [{ type: "stopped", reason: "crashed" }] });
		await settle();
		expect(store().phase).toBe("failed");
		const retry = store().retry();
		await select("B");
		closing.reject(new Error("old close"));
		await retry;
		await settle();
		expect(open.mock.calls.map(([s]) => s.sessionId)).toEqual(["A", "B"]);
		expect(store()).toMatchObject({ sessionId: "B", phase: "ready", error: null });
	});

	it("does not attach a recovered session after a newer selection", async () => {
		const lookup = deferred<string[]>();
		vi.mocked(listOpenSessions).mockReturnValue(lookup.promise);
		const attach = vi.fn();
		setRuntimePort(port({ open: async () => ready("B"), reattach: attach }));
		const recovered = store().recoverExisting();
		await select("B");
		lookup.resolve(["A"]);
		await recovered;
		await settle();
		expect(attach).not.toHaveBeenCalled();
		expect(store()).toMatchObject({ sessionId: "B", phase: "ready", error: null });
	});

	it("ignores failed submissions and successful answers from the old handle", async () => {
		const a = ready("A");
		const b = ready("B");
		const sent = deferred<void>();
		const answered = deferred<void>();
		vi.spyOn(a, "submit").mockReturnValueOnce(sent.promise).mockReturnValueOnce(answered.promise);
		setRuntimePort(port({ open: async ({ sessionId }) => (sessionId === "A" ? a : b) }));
		await select("A");
		await settle();
		const sending = store().send("old");
		const answering = store().answer({ kind: "confirm", requestId: "same", value: true });
		await select("B");
		b.push({
			seq: 2,
			events: [
				{
					type: "ui-requested",
					request: {
						kind: "confirm",
						requestId: "same",
						title: "B",
						message: null,
						timeoutMs: null,
					},
				},
			],
		});
		await settle();
		sent.reject(new Error("A failed"));
		answered.resolve();
		await Promise.all([sending, answering]);
		expect(store()).toMatchObject({
			sessionId: "B",
			phase: "awaiting-input",
			error: null,
			pendingRequests: [{ title: "B" }],
		});
		expect(b.submitted).toEqual([]);
	});

	it.each(["history", "open", "snapshot", "rejected", "unsupported"])(
		"turns a stalled %s into a retryable error",
		async (stage) => {
			const history = deferred<SessionHistoryDto>();
			const opening = deferred<RuntimeHandle>();
			if (stage === "history") read.mockReturnValueOnce(history.promise);
			setRuntimePort(
				port({
					open: async () => (stage === "open" ? opening.promise : new FakeHandle()),
					snapshot:
						stage === "unsupported"
							? undefined
							: async () => {
									if (stage === "snapshot") return new Promise(() => {});
									if (stage === "rejected") throw new Error("no snapshot");
									return { ...readySnapshot, sessionId: "A" };
								},
				}),
			);
			const openingA = select("A");
			await settle();
			await vi.advanceTimersByTimeAsync(20_000);
			expect(store()).toMatchObject({
				sessionId: "A",
				phase: "failed",
				error: expect.stringContaining("重新打开"),
			});
			history.resolve(disk("late"));
			opening.resolve(new FakeHandle());
			await openingA;
			await settle();
			expect(store().phase).toBe("failed");
			setRuntimePort(port({ open: async () => ready("A") }));
			await store().retry();
			await settle();
			expect(store()).toMatchObject({ phase: "ready", error: null });
		},
	);
});

describe("active transcript and usage", () => {
	it("treats disk totals as authoritative when detailed events are also present", async () => {
		const history = disk("A", { ...usage, totalTokens: 80 });
		history.events.push({ type: "turn-yielded", turnId: "t", status: "completed", usage });
		read.mockResolvedValueOnce(history);
		await select("A");
		expect(store().usage).toMatchObject({
			totalTokens: 80,
			turns: 1,
			history: [{ totalTokens: 22 }],
		});
	});

	it("does not charge the same turn twice when a live batch repeats", async () => {
		const handle = ready("A");
		setRuntimePort(port({ open: async () => handle }));
		read.mockResolvedValueOnce(disk("A", usage));
		await select("A");
		for (const seq of [2, 3]) {
			handle.push({
				seq,
				events: [{ type: "turn-yielded", turnId: "t", status: "completed", usage }],
			});
		}
		await settle();
		expect(store().usage).toMatchObject({
			totalTokens: 44,
			turns: 2,
			history: [{ totalTokens: 22 }],
		});
	});

	it("restores totals once, appends live usage and replaces both on branch navigation", async () => {
		const handle = ready("A");
		setRuntimePort(port({ open: async () => handle }));
		read.mockResolvedValueOnce(disk("old", usage));
		await select("A");
		await settle();
		expect(store().usage).toMatchObject({ turns: 1, totalTokens: 22, cost: 0.25, history: [] });
		await store().send("new");
		expect(handle.submitted).toEqual([{ kind: "prompt", text: "new", images: [] }]);
		handle.push({
			seq: 2,
			events: [{ type: "turn-yielded", turnId: "live", status: "completed", usage }],
		});
		await settle();
		expect(store().usage).toMatchObject({
			totalTokens: 44,
			cost: 0.5,
			history: [{ totalTokens: 22 }],
		});
		const leaf = disk("new", usage);
		leaf.events.push({
			type: "message-updated",
			messageId: "reply",
			role: "assistant",
			patch: { replaceText: "answer", status: "complete" },
		});
		read.mockResolvedValue(leaf);
		await store().refreshHistory();
		const expected = {
			messages: [
				{ role: "user", text: "new" },
				{ role: "assistant", text: "answer" },
			],
			usage: { totalTokens: 22, history: [] },
		};
		expect(store()).toMatchObject(expected);
		await store().close();
		setRuntimePort(port({ open: async () => ready("A") }));
		await select("A");
		await settle();
		expect(store()).toMatchObject({ ...expected, phase: "ready" });
		read.mockResolvedValueOnce(disk(""));
		await store().refreshHistory();
		expect(store()).toMatchObject({ messages: [], usage: { turns: 0 } });
	});

	it("shows usage without text and ignores old branch reads on return to A", async () => {
		const late = deferred<SessionHistoryDto>();
		read.mockResolvedValueOnce(disk("", usage)).mockReturnValueOnce(late.promise);
		await select("A");
		expect(store()).toMatchObject({ messages: [], usage: { totalTokens: 22 } });
		const refresh = store().refreshHistory();
		await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(2));
		await select("B");
		await select("A");
		late.resolve(disk("obsolete", usage));
		await refresh;
		await settle();
		// A stayed in the pool: the stale branch read is discarded and its
		// earlier live state (empty transcript, one usage turn) is kept.
		expect(store()).toMatchObject({
			messages: [],
			usage: { turns: 1 },
			phase: "ready",
		});
	});
});
