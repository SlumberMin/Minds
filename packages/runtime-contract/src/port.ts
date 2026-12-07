/**
 * The only runtime surface the renderer knows.
 *
 * Implementations: the Tauri bridge (production), the in-memory replay used by
 * tests and browser previews, and nothing else. No adapter terminology may
 * appear in this file.
 *
 * Events arrive as batches. The consumer must ack each batch after rendering it:
 * unacked batches are how the transport learns the UI is behind. See
 * docs/architecture/runtime-adapter.md §3.5.
 */
import type { HostCommand, RuntimeBatch, RuntimeDescriptor, SessionRef } from "./domain";

export interface RuntimePort {
	listRuntimes(): Promise<RuntimeDescriptor[]>;
	open(session: SessionRef, runtimeId: string): Promise<RuntimeHandle>;
	/**
	 * Take over a session the transport already owns, without opening it again.
	 *
	 * Optional: only transports that keep sessions alive across a webview
	 * reload can implement it — the in-memory replay cannot. Returns `null`
	 * when the transport holds no such session or does not support takeover.
	 */
	reattach?(sessionId: string): Promise<RuntimeHandle | null>;
}

export interface RuntimeHandle {
	readonly descriptor: RuntimeDescriptor;
	submit(command: HostCommand): Promise<void>;
	/** Yield batches until the handle closes or `signal` aborts. */
	events(signal?: AbortSignal): AsyncIterable<RuntimeBatch>;
	/** Tell the transport a batch has been rendered. */
	ack(seq: number): Promise<void>;
	close(): Promise<void>;
}
