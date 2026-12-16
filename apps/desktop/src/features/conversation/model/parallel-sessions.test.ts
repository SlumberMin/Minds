import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useConversationStore } from "./conversation-store";
import {
	deferred,
	type FakeHandle,
	port,
	ready,
	session,
	settle,
} from "./conversation-store.fixture";
import { setRuntimePort } from "./runtime-port";
import { MAX_OPEN_SESSIONS } from "./session-state-cache";

const store = useConversationStore.getState;
const select = (id: string) => store().switchTo(session(id), "omp");
const handles = new Map<string, FakeHandle>();

beforeEach(() => {
	vi.useFakeTimers();
	setRuntimePort(
		port({
			open: async ({ sessionId }) => {
				const handle = ready(sessionId);
				handles.set(sessionId, handle);
				return handle;
			},
		}),
	);
});

afterEach(async () => {
	await store().close();
	handles.clear();
	setRuntimePort(null);
	vi.useRealTimers();
});

it("keeps interleaved streams and identical request ids with their owners", async () => {
	for (const id of ["a", "b"]) {
		await select(id);
		await settle();
		await store().send(id);
	}
	const owner = store().retry;
	for (const [id, handle] of handles) {
		handle.push({
			seq: 2,
			events: [
				{ type: "turn-started", turnId: "turn" },
				{
					type: "message-updated",
					messageId: "reply",
					role: "assistant",
					patch: { appendText: id },
				},
				{
					type: "ui-requested",
					request: {
						kind: "confirm",
						requestId: "same",
						title: id,
						message: null,
						timeoutMs: null,
					},
				},
			],
		});
	}
	await settle();
	expect(store().retry).toBe(owner);
	expect(store().sessions.map((s) => s.label)).toEqual(["等待答复", "等待答复"]);
	for (const id of ["a", "b", "a"]) {
		await select(id);
		expect(store().messages.map((message) => message.text)).toEqual([id, id]);
		expect(store().pendingRequests).toMatchObject([{ kind: "confirm", title: id }]);
	}
	await store().answer({ kind: "confirm", requestId: "same", value: false });
	await select("b");
	expect(store().pendingRequests).toHaveLength(1);
	expect(handles.get("b")?.submitted).toHaveLength(1);
	await store().answer({ kind: "confirm", requestId: "same", value: true });
	for (const handle of handles.values()) {
		handle.push({
			seq: 3,
			events: [{ type: "turn-yielded", turnId: "turn", status: "completed", usage: null }],
		});
	}
	await settle();
	expect(store().sessions.map((s) => s.label)).toEqual(["空闲", "空闲"]);
	await select("a");
	expect(store().pendingRequests).toHaveLength(0);
	expect(handles.get("a")?.acked).toEqual([1, 2, 3]);
	expect(handles.get("a")?.submitted.at(-1)).toMatchObject({ answer: { value: false } });
	expect(handles.get("b")?.submitted.at(-1)).toMatchObject({ answer: { value: true } });
});

it("waits for a background stop through a switch and surfaces retryable errors", async () => {
	await select("a");
	await settle();
	await store().send("long");
	const a = handles.get("a");
	if (!a) throw new Error("expected a handle");
	const closed = deferred<void>();
	const close = vi.spyOn(a, "close").mockReturnValueOnce(closed.promise);
	await select("b");
	await settle();
	const stop = store().stopSession("a");
	expect(store().sessions[0]?.closing).toBe(true);
	await select("a");
	expect(store().phase).toBe("opening");
	await select("b");
	closed.reject(new Error("close timeout"));
	expect(await stop).toBe(false);
	expect(store().sessions[0]?.error).toBe("close timeout");
	expect(await store().stopSession("a")).toBe(true);
	expect(close).toHaveBeenCalledTimes(2);
	expect(store().sessions.map((s) => s.id)).toEqual(["b"]);
	expect(store().sessionNotice).toContain("已停止");
	await store().send("still connected");
	expect(handles.get("b")?.submitted).toHaveLength(1);
});

it("never evicts a live session at capacity and opens another after a confirmed stop", async () => {
	for (let i = 0; i < MAX_OPEN_SESSIONS; i++) await select(String(i));
	await settle();
	const active = store().sessionId;
	await select("overflow");
	expect(store().sessionId).toBe(active);
	expect(store().sessionNotice).toContain("最多同时打开");
	expect(handles.has("overflow")).toBe(false);
	await store().stopSession("0");
	await select("overflow");
	await settle();
	expect(store().sessionId).toBe("overflow");
	expect(store().sessions).toHaveLength(MAX_OPEN_SESSIONS);
});

it("does not report stop success before a late open releases its slot", async () => {
	const opening = deferred<FakeHandle>();
	const handle = ready("a");
	const close = vi.spyOn(handle, "close");
	setRuntimePort(port({ open: () => opening.promise }));
	await select("a");
	await settle();
	const stop = store().stopSession("a");
	await vi.advanceTimersByTimeAsync(13_000);
	expect(await stop).toBe(false);
	expect(store().sessions[0]?.error).toContain("超时");
	opening.resolve(handle);
	await settle();
	expect(await store().stopSession("a")).toBe(true);
	expect(close).toHaveBeenCalledOnce();
	expect(store().sessions).toEqual([]);
});

it("restores each task's project before the runtime has reported its directory", async () => {
	await store().open({ ...session("a"), workspaceId: "project-a" }, "omp");
	await store().open({ ...session("b"), workspaceId: "project-b" }, "omp");
	await select("a");
	expect(store().workspaceId).toBe("project-a");
	await select("b");
	expect(store().workspaceId).toBe("project-b");
});

it("retains an image-only submission for retry and never attributes it to another session", async () => {
	await select("a");
	await settle();
	const images = [{ source: "data:image/png;base64,YQ==", mimeType: "image/png" }];
	await store().send("", images);
	handles.get("a")?.push({
		seq: 2,
		events: [
			{ type: "turn-started", turnId: "t" },
			{
				type: "notice",
				notice: { level: "error", code: "model.access-denied", message: "访问受限" },
			},
			{ type: "turn-yielded", turnId: "t", status: "failed", usage: null },
		],
	});
	await settle();
	expect(store().lastPrompt).toEqual({ text: "", images });
	expect(store().modelAccessDenied).toBe(true);
	await select("b");
	expect(store().lastPrompt).toBeNull();
	expect(store().modelAccessDenied).toBe(false);
	await select("a");
	expect(store().lastPrompt).toEqual({ text: "", images });
});
