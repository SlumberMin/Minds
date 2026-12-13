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
import { vi } from "vitest";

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

export const session = (sessionId: string): SessionRef => ({ sessionId, cwd: null, title: null });

export const readySnapshot: SessionSnapshot = {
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

export class FakeHandle implements RuntimeHandle {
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

export function port(options: {
	open?: RuntimePort["open"];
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
export async function settle(): Promise<void> {
	for (let round = 0; round < 5; round += 1) {
		await vi.advanceTimersByTimeAsync(0);
	}
}

export function deferred<T>() {
	let resolve!: (value: T) => void;
	let reject!: (error: Error) => void;
	const promise = new Promise<T>((ok, fail) => {
		resolve = ok;
		reject = fail;
	});
	return { promise, resolve, reject };
}

export function ready(id: string) {
	const handle = new FakeHandle();
	handle.push({ seq: 1, events: [{ type: "bound", session: session(id) }] });
	return handle;
}
