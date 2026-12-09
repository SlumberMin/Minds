/**
 * Tauri implementation of `RuntimePort`.
 *
 * The only module allowed to import `@tauri-apps/api`. Everything crossing this
 * boundary is parsed with the contract parsers before it reaches a store, so a
 * broken payload fails here with a path instead of corrupting UI state.
 */

import type { EventScript } from "@minds/runtime-contract";
import {
	AsyncQueue,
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
import { listen } from "@tauri-apps/api/event";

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

async function listenToSession(sessionId: string) {
	const batches = new AsyncQueue<RuntimeBatch>();
	let failure: unknown;
	const unlisten = await listen<unknown>(BATCH_EVENT, ({ payload }) => {
		if (typeof payload !== "object" || payload === null) return;
		if (!("sessionId" in payload) || payload.sessionId !== sessionId) return;
		try {
			batches.push(parseBatch(payload));
		} catch (error) {
			failure = error;
			batches.end();
		}
	});

	return {
		batches,
		get failure(): unknown {
			return failure;
		},
		close: () => {
			unlisten();
			batches.end();
		},
	};
}

type SessionEvents = Awaited<ReturnType<typeof listenToSession>>;

class TauriRuntimeHandle implements RuntimeHandle {
	readonly descriptor: RuntimeDescriptor;
	#sessionId: string;
	#closed = false;
	#stream: SessionEvents;

	constructor(descriptor: RuntimeDescriptor, sessionId: string, stream: SessionEvents) {
		this.descriptor = descriptor;
		this.#sessionId = sessionId;
		this.#stream = stream;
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
		this.#stream.close();
		await call<void>("close_session", { sessionId: this.#sessionId });
	}

	async *#iterate(signal?: AbortSignal): AsyncGenerator<RuntimeBatch> {
		const onAbort = (): void => {
			void this.close().catch(() => undefined);
		};
		signal?.addEventListener("abort", onAbort, { once: true });

		try {
			if (signal?.aborted) return;
			for await (const batch of this.#stream.batches) {
				if (this.#closed) return;
				yield batch;
			}
			if (this.#stream.failure) throw this.#stream.failure;
		} finally {
			signal?.removeEventListener("abort", onAbort);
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
		// The host can emit its bound event before the invoke resolves.
		const stream = await listenToSession(session.sessionId);
		let opened = false;
		try {
			const raw = await call<unknown>("open_session", {
				sessionId: session.sessionId,
				runtime: isOmp ? "omp" : "synthetic",
				script: isOmp ? null : this.#script,
				cwd: session.cwd,
				workspaceId: session.workspaceId ?? null,
				approvalMode: this.#approvalMode,
			});
			opened = true;
			return new TauriRuntimeHandle(parseRuntimeDescriptor(raw), session.sessionId, stream);
		} catch (error) {
			stream.close();
			if (opened)
				await call<void>("close_session", { sessionId: session.sessionId }).catch(() => undefined);
			throw error;
		}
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
		return new TauriRuntimeHandle(descriptor, sessionId, await listenToSession(sessionId));
	}
}
