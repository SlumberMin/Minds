import type { SessionRef } from "@minds/runtime-contract";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useConversationStore } from "./conversation-store";
import { deferred, port, ready, readySnapshot, settle } from "./conversation-store.fixture";
import { setRuntimePort } from "./runtime-port";

const store = useConversationStore.getState;
const ref = { sessionId: "a", workspaceId: "project", cwd: "/project", title: "原始会话" };
beforeEach(() => {
	vi.useFakeTimers();
});
afterEach(async () => {
	await store().close();
	setRuntimePort(null);
	vi.useRealTimers();
});

it("keeps the transcript and workspace, waiting for close without replaying prompts", async () => {
	const old = ready("a");
	const next = ready("a");
	const closed = deferred<void>();
	const finish = old.close.bind(old);
	old.close = async () => {
		await closed.promise;
		await finish();
	};
	const open = vi.fn(async (_ref: SessionRef) => next).mockResolvedValueOnce(old);
	setRuntimePort(port({ open }));
	await store().open(ref, "omp");
	await settle();
	await store().send("hello");
	expect(store().reconnect()).toBe(false);
	old.push({
		seq: 2,
		events: [
			{ type: "turn-started", turnId: "t" },
			{ type: "turn-yielded", turnId: "t", status: "completed", usage: null },
		],
	});
	await settle();
	useConversationStore.setState({ model: readySnapshot.model });
	const before = store();
	expect(before.reconnect()).toBe(true);
	expect(store().phase).toBe("opening");
	expect(store().messages).toBe(before.messages);
	expect(store().turns).toBe(before.turns);
	expect(before.reconnect()).toBe(false);
	await settle();
	expect(open).toHaveBeenCalledTimes(1);
	closed.resolve();
	await settle();
	expect(open).toHaveBeenLastCalledWith({ ...ref, resumeModel: before.model }, "omp");
	expect(open).toHaveBeenCalledTimes(2);
	expect(store().phase).toBe("ready");
	expect(store().sessionId).toBe("a");
	expect(store().messages[0]?.text).toBe("hello");
	await before.send("stale");
	expect(next.submitted).toEqual([]);
	await store().send("next");
	expect(next.submitted).toHaveLength(1);
});

it("does not attach to the old runtime after a failed close", async () => {
	const old = ready("a");
	old.close = async () => {
		throw new Error("无法关闭旧连接");
	};
	const open = vi.fn(async () => old);
	setRuntimePort(port({ open }));
	await store().open(ref, "omp");
	await settle();
	expect(store().reconnect()).toBe(true);
	await settle();
	expect(open).toHaveBeenCalledTimes(1);
	expect(store().phase).toBe("failed");
	expect(store().error).toContain("无法关闭旧连接");
});

it("does not reopen after another workspace was selected during close", async () => {
	const old = ready("a");
	const closed = deferred<void>();
	old.close = () => closed.promise;
	const open = vi.fn(async (r: SessionRef) => ready(r.sessionId)).mockResolvedValueOnce(old);
	setRuntimePort(port({ open }));
	await store().open(ref, "omp");
	await settle();
	expect(store().reconnect()).toBe(true);
	await store().switchTo({ ...ref, sessionId: "b", cwd: "/other", workspaceId: "other" }, "omp");
	closed.resolve();
	await settle();
	expect(open).toHaveBeenCalledTimes(2);
	expect(store().sessionId).toBe("b");
});
