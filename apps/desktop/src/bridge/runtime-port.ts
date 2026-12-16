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
	parseSessionSnapshot,
	type RuntimeBatch,
	type RuntimeDescriptor,
	type RuntimeHandle,
	type RuntimePort,
	type SessionRef,
	type SessionSnapshot,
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

function parseBatch(payload: unknown, path = "runtime batch"): RuntimeBatch {
	if (typeof payload !== "object" || payload === null) {
		throw new Error(`${path}: expected object`);
	}
	const record = payload as { seq?: unknown; events?: unknown };
	if (typeof record.seq !== "number" || !Number.isInteger(record.seq)) {
		throw new Error(`${path}: seq must be an integer`);
	}
	if (!Array.isArray(record.events)) {
		throw new Error(`${path}: events must be an array`);
	}
	return {
		seq: record.seq,
		events: record.events.map((event, index) =>
			parseRuntimeEvent(event, `${path}.events[${index}]`),
		),
	};
}

/** Mirror of `SessionReplay` in src-tauri/src/session.rs. */
interface SessionReplay {
	batches: RuntimeBatch[];
	/** False when the host no longer retains everything after the asked cursor. */
	complete: boolean;
	cursor: number;
}

function parseReplay(payload: unknown): SessionReplay {
	if (typeof payload !== "object" || payload === null) {
		throw new Error("session replay: expected object");
	}
	const record = payload as { batches?: unknown; complete?: unknown; cursor?: unknown };
	if (!Array.isArray(record.batches)) {
		throw new Error("session replay.batches: expected an array");
	}
	if (typeof record.complete !== "boolean") {
		throw new Error("session replay.complete: expected a boolean");
	}
	if (typeof record.cursor !== "number" || !Number.isInteger(record.cursor)) {
		throw new Error("session replay.cursor: expected an integer");
	}
	return {
		batches: record.batches.map((batch, index) => parseBatch(batch, `replay[${index}]`)),
		complete: record.complete,
		cursor: record.cursor,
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
	readonly snapshot: SessionSnapshot | null;
	#sessionId: string;
	#closed = false;
	#stream: SessionEvents;
	/** Last sequence this handle has handed out. */
	#cursor: number;

	constructor(
		descriptor: RuntimeDescriptor,
		sessionId: string,
		stream: SessionEvents,
		snapshot: SessionSnapshot | null = null,
	) {
		this.descriptor = descriptor;
		this.#sessionId = sessionId;
		this.#stream = stream;
		this.snapshot = snapshot;
		this.#cursor = snapshot?.cursor ?? 0;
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
		try {
			await call<void>("close_session", { sessionId: this.#sessionId });
		} catch (error) {
			if (error instanceof Error && "code" in error && error.code === "unknown-session") return;
			// A failed close must stay retryable: the host may still hold the
			// session, and latching #closed would leak it permanently.
			this.#closed = false;
			throw error;
		}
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
				for (const ordered of await this.#inOrder(batch)) yield ordered;
			}
			if (this.#stream.failure) throw this.#stream.failure;
		} finally {
			signal?.removeEventListener("abort", onAbort);
			await this.close();
		}
	}

	/**
	 * A batch plus anything the host emitted before it that never arrived here.
	 *
	 * A gap in the sequence means the host broadcast something this listener
	 * never saw — a takeover that subscribed a moment late, or a frame dropped
	 * while the webview was reloading. The host keeps a bounded log per session,
	 * so the missing batches are asked for instead of silently skipped. Anything
	 * already handed out is dropped by sequence, which is what makes a replay
	 * overlapping the live stream harmless.
	 */
	async #inOrder(batch: RuntimeBatch): Promise<RuntimeBatch[]> {
		// Host notices are sent outside the pump's numbering and are never replayed.
		if (batch.seq === 0) return [batch];
		if (batch.seq <= this.#cursor) return [];
		if (batch.seq === this.#cursor + 1) {
			this.#cursor = batch.seq;
			return [batch];
		}
		const missed = await this.#replay(this.#cursor, batch.seq);
		this.#cursor = batch.seq;
		return [...missed, batch];
	}

	async #replay(afterSeq: number, beforeSeq: number): Promise<RuntimeBatch[]> {
		try {
			const raw = await call<unknown>("replay_session_batches", {
				sessionId: this.#sessionId,
				afterSeq,
			});
			const replay = parseReplay(raw);
			const filled = replay.batches.filter(
				(batch) => batch.seq > afterSeq && batch.seq < beforeSeq,
			);
			if (replay.complete) return filled;
			// The host's log no longer reaches back to the gap (audit 2026-12-09):
			// say so instead of presenting a partial replay as the whole story.
			// seq 0 is the host-notice lane, never renumbered or replayed.
			return [
				{
					seq: 0,
					events: [
						{
							type: "notice",
							notice: {
								level: "warning",
								message: "有一段实时事件已超出可补发范围，完整内容以重新打开后的记录为准。",
								code: "replay.incomplete",
							},
						},
					],
				},
				...filled,
			];
		} catch {
			// A gap the host cannot fill is shown as it arrived rather than lost:
			// the transcript on disk still carries the older events.
			return [];
		}
	}
}

export class TauriRuntimePort implements RuntimePort {
	#script: EventScript;

	constructor(script: EventScript) {
		this.#script = script;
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
				resumeModel: session.resumeModel
					? {
							provider: session.resumeModel.provider,
							modelId: session.resumeModel.modelId,
							thinkingLevel: session.resumeModel.thinkingLevel,
						}
					: null,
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
	 * What the shell knows about a session it holds, without asking the runtime.
	 *
	 * `null` means the shell holds no such session — which is the answer to a
	 * conversation stuck at "connecting" that no event will ever resolve.
	 */
	async snapshot(sessionId: string): Promise<SessionSnapshot | null> {
		const raw = await call<unknown>("session_snapshot", { sessionId });
		if (raw === null || raw === undefined) return null;
		return parseSessionSnapshot(raw);
	}

	/**
	 * Take over a session the shell already owns, after a webview reload.
	 *
	 * The shell keeps the runtime process, its pump and the event broadcast
	 * alive across reloads; only the renderer's state is gone. Opening the
	 * session again would be refused ("already open"), so a handle is built
	 * without a round-trip: submit, ack and the broadcast stream are all
	 * addressed by session id alone.
	 *
	 * Subscribe before reading the cursor. Events sent during discovery are
	 * buffered, and the snapshot cursor suppresses duplicates.
	 */
	async reattach(sessionId: string): Promise<RuntimeHandle | null> {
		const stream = await listenToSession(sessionId);
		let attached = false;
		try {
			const snapshot = await this.snapshot(sessionId);
			if (!snapshot) return null;
			const runtimes = await this.listRuntimes();
			const descriptor =
				runtimes.find((runtime) => runtime.id === snapshot.runtimeId) ??
				runtimes.find((runtime) => runtime.id === "omp") ??
				runtimes[0];
			if (!descriptor) return null;
			attached = true;
			return new TauriRuntimeHandle(descriptor, sessionId, stream, snapshot);
		} finally {
			if (!attached) stream.close();
		}
	}
}
