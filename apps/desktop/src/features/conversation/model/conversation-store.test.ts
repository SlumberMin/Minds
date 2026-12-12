import type {
	HostCommand,
	RuntimeBatch,
	RuntimeDescriptor,
	RuntimeHandle,
	RuntimePort,
	SessionRef,
	SessionSnapshot,
} from "@minds/runtime-contract";
import { AsyncQueue } from "@minds/runtime-contract";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useConversationStore } from "./conversation-store";
import { setRuntimePort } from "./runtime-port";

const descriptor: RuntimeDescriptor = {
	id: "omp",
	kind: "omp",
	displayName: "OMP",
	version: null,
	source: "system",
	capabilities: {
		streaming: true,
		toolCalls: true,
		interrupt: true,
		uiRequests: true,
		approvals: true,
		sessionList: false,
		subagents: true,
		modelSwitch: true,
	},
};

const session = (sessionId: string): SessionRef => ({ sessionId, cwd: null, title: null });

const readySnapshot: SessionSnapshot = {
	sessionId: "s1",
	runtimeId: "omp",
	status: "ready",
	cursor: 4,
	retainedFrom: 1,
	cwd: "/repo",
	title: "任务",
	model: {
		provider: "provider",
		modelId: "model",
		modelName: "Model",
		thinkingLevel: "high",
		thinkingLevels: ["auto", "low", "high"],
	},
};

class FakeHandle implements RuntimeHandle {
	readonly descriptor = descriptor;
	readonly snapshot: SessionSnapshot | null;
	readonly submitted: HostCommand[] = [];
	readonly acked: number[] = [];
	#queue = new AsyncQueue<RuntimeBatch>();

	constructor(snapshot: SessionSnapshot | null = null) {
		this.snapshot = snapshot;
	}

	push(batch: RuntimeBatch): void {
		this.#queue.push(batch);
	}

	async submit(command: HostCommand): Promise<void> {
		this.submitted.push(command);
	}

	events(signal?: AbortSignal): AsyncIterable<RuntimeBatch> {
		return this.#iterate(signal);
	}

	async *#iterate(signal?: AbortSignal): AsyncGenerator<RuntimeBatch> {
		for await (const batch of this.#queue) {
			if (signal?.aborted) return;
			yield batch;
		}
	}

	async ack(seq: number): Promise<void> {
		this.acked.push(seq);
	}

	async close(): Promise<void> {
		this.#queue.end();
	}
}

function port(options: {
	open?: () => Promise<RuntimeHandle>;
	reattach?: (sessionId: string) => Promise<RuntimeHandle | null>;
	snapshot?: (sessionId: string) => Promise<SessionSnapshot | null>;
}): RuntimePort {
	return {
		listRuntimes: async () => [descriptor],
		open: options.open ?? (async () => new FakeHandle()),
		reattach: options.reattach,
		snapshot: options.snapshot,
	};
}

/** Let the store's background open finish without moving the clock. */
async function settle(): Promise<void> {
	for (let round = 0; round < 5; round += 1) {
		await vi.advanceTimersByTimeAsync(0);
	}
}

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
		first.push({
			seq: 1,
			events: [{ type: "bound", session: { sessionId: "a", cwd: "/a", title: "A" } }],
		});
		await vi.advanceTimersByTimeAsync(WATCHDOG_MS);

		const state = useConversationStore.getState();
		expect(state.sessionId).toBe("b");
		expect(state.phase).toBe("ready");
		expect(state.cwd).toBe("/b");
		expect(state.error).toBeNull();
	});
});
