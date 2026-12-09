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
});
