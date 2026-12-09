import { parseEventScript } from "@minds/runtime-contract";
import demoScript from "@minds/runtime-contract/fixtures/demo-conversation.json";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TauriRuntimePort } from "./runtime-port";

const mock = vi.hoisted(() => ({
	handle: null as ((event: { payload: unknown }) => void) | null,
	unlisten: vi.fn(),
	invoke: vi.fn<(name: string, args: Record<string, unknown>) => Promise<unknown>>(),
}));

vi.mock("@tauri-apps/api/event", () => ({
	listen: async (_name: string, listener: NonNullable<typeof mock.handle>) => {
		mock.handle = listener;
		return mock.unlisten;
	},
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mock.invoke }));

const script = parseEventScript(demoScript);
const session = { sessionId: "current", workspaceId: "registered-project", cwd: null, title: null };

beforeEach(() => {
	mock.handle = null;
	vi.resetAllMocks();
});

describe("desktop runtime binding", () => {
	it("collects an early bound frame and ignores frames from other sessions", async () => {
		mock.invoke.mockImplementation(async (name) => {
			if (name !== "open_session") return;
			expect(mock.handle).not.toBeNull();
			mock.handle?.({ payload: { sessionId: "previous", seq: "invalid" } });
			mock.handle?.({
				payload: { sessionId: "current", seq: 1, events: [{ type: "bound", session }] },
			});
			return script.runtime;
		});

		const handle = await new TauriRuntimePort(script).open(session, "omp");
		expect(mock.invoke).toHaveBeenCalledWith(
			"open_session",
			expect.objectContaining({ workspaceId: "registered-project" }),
		);
		const reader = handle.events()[Symbol.asyncIterator]();
		expect(await reader.next()).toMatchObject({
			done: false,
			value: { seq: 1, events: [{ type: "bound" }] },
		});
		await handle.ack(1);
		expect(mock.invoke).toHaveBeenCalledWith("ack_batch", { sessionId: "current", seq: 1 });
		await reader.return?.();
		expect(mock.unlisten).toHaveBeenCalledOnce();
	});

	it("unsubscribes if opening the session fails", async () => {
		mock.invoke.mockRejectedValueOnce(new Error("start failed"));
		await expect(new TauriRuntimePort(script).open(session, "omp")).rejects.toThrow("start failed");
		expect(mock.unlisten).toHaveBeenCalledOnce();
		expect(mock.invoke).toHaveBeenCalledTimes(1);
	});

	it("fills a gap from the host's log and drops what it already handed out", async () => {
		mock.invoke.mockImplementation(async (name) => {
			if (name === "open_session") return script.runtime;
			if (name === "replay_session_batches") {
				return {
					batches: [
						{ seq: 1, events: [{ type: "bound", session }] },
						{ seq: 2, events: [{ type: "session-settled" }] },
						{ seq: 3, events: [{ type: "session-settled" }] },
					],
					complete: true,
					cursor: 3,
				};
			}
			return undefined;
		});

		const handle = await new TauriRuntimePort(script).open(session, "omp");
		const reader = handle.events()[Symbol.asyncIterator]();
		// Batches 1 and 2 were broadcast before this listener saw anything.
		mock.handle?.({
			payload: { sessionId: "current", seq: 3, events: [{ type: "session-settled" }] },
		});

		expect((await reader.next()).value).toMatchObject({ seq: 1 });
		expect((await reader.next()).value).toMatchObject({ seq: 2 });
		expect((await reader.next()).value).toMatchObject({ seq: 3 });
		expect(mock.invoke).toHaveBeenCalledWith("replay_session_batches", {
			sessionId: "current",
			afterSeq: 0,
		});

		// A replay overlapping the live stream must not apply anything twice.
		mock.handle?.({ payload: { sessionId: "current", seq: 3, events: [] } });
		mock.handle?.({
			payload: { sessionId: "current", seq: 4, events: [{ type: "session-settled" }] },
		});
		expect((await reader.next()).value).toMatchObject({ seq: 4 });
		await reader.return?.();
	});

	it("takes a session back from the cursor the host reports", async () => {
		const snapshot = {
			sessionId: "current",
			runtimeId: "omp",
			status: "ready",
			cursor: 7,
			retainedFrom: 1,
			cwd: "/repo",
			title: "任务",
			model: null,
		};
		mock.invoke.mockImplementation(async (name) => {
			if (name === "session_snapshot") return snapshot;
			if (name === "list_runtimes") return [script.runtime];
			if (name === "replay_session_batches") {
				return {
					batches: [{ seq: 8, events: [{ type: "session-settled" }] }],
					complete: true,
					cursor: 9,
				};
			}
			return undefined;
		});

		const handle = await new TauriRuntimePort(script).reattach("current");
		expect(handle?.snapshot).toMatchObject({ status: "ready", cursor: 7, cwd: "/repo" });
		const reader = handle?.events()[Symbol.asyncIterator]();
		// Broadcast between reading the snapshot and subscribing: a gap, not a loss.
		mock.handle?.({
			payload: { sessionId: "current", seq: 9, events: [{ type: "session-settled" }] },
		});

		expect((await reader?.next())?.value).toMatchObject({ seq: 8 });
		expect((await reader?.next())?.value).toMatchObject({ seq: 9 });
		expect(mock.invoke).toHaveBeenCalledWith("replay_session_batches", {
			sessionId: "current",
			afterSeq: 7,
		});
		await reader?.return?.();
	});

	it("refuses to take back a session the host does not hold", async () => {
		mock.invoke.mockImplementation(async (name) =>
			name === "session_snapshot" ? null : undefined,
		);
		expect(await new TauriRuntimePort(script).reattach("current")).toBeNull();
		expect(mock.invoke).toHaveBeenCalledTimes(1);
	});
});
