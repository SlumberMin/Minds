/**
 * Tauri implementation of `RuntimePort`.
 *
 * The only module allowed to import `@tauri-apps/api`. Everything crossing this
 * boundary is parsed with the contract parsers before it reaches a store, so a
 * broken payload fails here with a path instead of corrupting UI state.
 */

import type { EventScript } from "@minds/runtime-contract";
import {
	type HostCommand,
	parseRuntimeDescriptor,
	parseRuntimeDescriptorList,
	parseRuntimeEvent,
	type RuntimeBatch,
	type RuntimeDescriptor,
	type RuntimeHandle,
	type RuntimePort,
	type SessionRef,
} from "@minds/runtime-contract";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

const BATCH_EVENT = "minds://runtime/batch";

interface RpcErrorShape {
	code?: unknown;
	message?: unknown;
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as RpcErrorShape;
		if (typeof shape.message === "string") {
			// The code is how callers tell a predictable refusal ("already open")
			// from an unexpected failure; keep it on the error object.
			const runtimeError = new Error(shape.message);
			if (typeof shape.code === "string") {
				(runtimeError as Error & { code?: string }).code = shape.code;
			}
			return runtimeError;
		}
	}
	return new Error(String(error));
}

async function call<T>(command: string, args: Record<string, unknown>): Promise<T> {
	try {
		return await invoke<T>(command, args);
	} catch (error) {
		throw toError(error);
	}
}

function parseBatch(payload: unknown): RuntimeBatch {
	if (typeof payload !== "object" || payload === null) {
		throw new Error("runtime batch: expected object");
	}
	const record = payload as { seq?: unknown; events?: unknown };
	if (typeof record.seq !== "number" || !Number.isInteger(record.seq)) {
		throw new Error("runtime batch: seq must be an integer");
	}
	if (!Array.isArray(record.events)) {
		throw new Error("runtime batch: events must be an array");
	}
	return {
		seq: record.seq,
		events: record.events.map((event, index) => parseRuntimeEvent(event, `batch[${index}]`)),
	};
}

class TauriRuntimeHandle implements RuntimeHandle {
	readonly descriptor: RuntimeDescriptor;
	#sessionId: string;
	#closed = false;

	constructor(descriptor: RuntimeDescriptor, sessionId: string) {
		this.descriptor = descriptor;
		this.#sessionId = sessionId;
	}

	async submit(command: HostCommand): Promise<void> {
		await call<void>("submit_command", { sessionId: this.#sessionId, command });
	}

	events(signal?: AbortSignal): AsyncIterable<RuntimeBatch> {
		return this.#iterate(signal);
	}

	async ack(seq: number): Promise<void> {
		await call<void>("ack_batch", { sessionId: this.#sessionId, seq });
	}

	async close(): Promise<void> {
		if (this.#closed) return;
		this.#closed = true;
		await call<void>("close_session", { sessionId: this.#sessionId });
	}

	async *#iterate(signal?: AbortSignal): AsyncGenerator<RuntimeBatch> {
		const queue: RuntimeBatch[] = [];
		const waiters: Array<(batch: RuntimeBatch | null) => void> = [];
		let ended = false;

		const push = (batch: RuntimeBatch): void => {
			const waiter = waiters.shift();
			if (waiter) waiter(batch);
			else queue.push(batch);
		};
		const end = (): void => {
			ended = true;
			for (const waiter of waiters.splice(0)) waiter(null);
		};

		const unlisten: UnlistenFn = await listen(BATCH_EVENT, (event) => {
			push(parseBatch(event.payload));
		});

		const onAbort = (): void => {
			void this.close().finally(end);
		};
		signal?.addEventListener("abort", onAbort, { once: true });

		try {
			while (true) {
				const batch = queue.shift();
				if (batch) {
					yield batch;
					continue;
				}
				if (ended) return;
				const next = await new Promise<RuntimeBatch | null>((resolve) => {
					waiters.push(resolve);
				});
				if (!next) return;
				yield next;
			}
		} finally {
			signal?.removeEventListener("abort", onAbort);
			unlisten();
			await this.close();
		}
	}
}

export class TauriRuntimePort implements RuntimePort {
	#script: EventScript;
	#approvalMode: string;

	constructor(script: EventScript, approvalMode = "always-ask") {
		this.#script = script;
		this.#approvalMode = approvalMode;
	}

	async listRuntimes(): Promise<RuntimeDescriptor[]> {
		const raw = await call<unknown>("list_runtimes", {});
		return parseRuntimeDescriptorList(raw);
	}

	async open(session: SessionRef, runtimeId: string): Promise<RuntimeHandle> {
		// `omp` is the real runtime; anything else replays a bundled script.
		const isOmp = runtimeId === "omp";
		const raw = await call<unknown>("open_session", {
			sessionId: session.sessionId,
			runtime: isOmp ? "omp" : "synthetic",
			// The synthetic branch replays a script; the OMP branch ignores it.
			script: isOmp ? null : this.#script,
			cwd: session.cwd,
			approvalMode: this.#approvalMode,
		});
		return new TauriRuntimeHandle(parseRuntimeDescriptor(raw), session.sessionId);
	}

	/**
	 * Take over a session the shell already owns, after a webview reload.
	 *
	 * The shell keeps the runtime process, its pump and the event broadcast
	 * alive across reloads; only the renderer's state is gone. Opening the
	 * session again would be refused ("already open"), so a handle is built
	 * without a round-trip: submit, ack and the broadcast stream are all
	 * addressed by session id alone. The descriptor comes from the runtime
	 * list, preferring `omp` the way `open_session` does.
	 */
	async reattach(sessionId: string): Promise<RuntimeHandle | null> {
		const runtimes = await this.listRuntimes();
		const descriptor = runtimes.find((runtime) => runtime.id === "omp") ?? runtimes[0];
		if (!descriptor) return null;
		return new TauriRuntimeHandle(descriptor, sessionId);
	}
}
