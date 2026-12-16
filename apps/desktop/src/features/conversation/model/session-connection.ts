import type { RuntimeHandle, SessionRef } from "@minds/runtime-contract";
import { getRuntimePort } from "./runtime-port";

/**
 * Host close and reattach are addressed by session id alone. In A → B → A,
 * the second A must wait for any late first handle to be closed. B can start
 * immediately, regardless of how long A takes.
 */
const pending = new Map<string, Promise<unknown>>();

function track<T>(id: string, result: Promise<T>): Promise<T> {
	pending.set(id, result);
	const clear = () => {
		if (pending.get(id) === result) pending.delete(id);
	};
	void result.then(clear, clear);
	return result;
}

function forSession<T>(id: string, run: () => Promise<T>): Promise<T> {
	const previous = pending.get(id);
	return track(id, previous ? previous.then(run, run) : run());
}

function isAlreadyOpen(error: unknown): boolean {
	return error instanceof Error && "code" in error && error.code === "session-already-open";
}

/** Only an explicit reopen creates a new owner for an existing session. */
export class SessionConnection {
	readonly session: SessionRef;
	readonly runtimeId: string;
	readonly controller = new AbortController();
	handle: RuntimeHandle | null = null;
	painted: Promise<void> = Promise.resolve();
	opening: Promise<RuntimeHandle | null> | null = null;
	revision = 0;
	private acquiring: Promise<RuntimeHandle | null> | null = null;
	private closing: Promise<void> | null = null;

	constructor(session: SessionRef, runtimeId: string) {
		this.session = session;
		this.runtimeId = runtimeId;
	}

	/** Stop waiting immediately on close, even if the underlying IPC is still pending. */
	async whileActive<T>(work: Promise<T>): Promise<T | null> {
		const { signal } = this.controller;
		if (signal.aborted) return null;
		let cancel!: () => void;
		const cancelled = new Promise<null>((resolve) => {
			cancel = () => resolve(null);
			signal.addEventListener("abort", cancel, { once: true });
		});
		try {
			return await Promise.race([work, cancelled]);
		} finally {
			signal.removeEventListener("abort", cancel);
		}
	}

	acquire(
		takeover: boolean,
		install: (handle: RuntimeHandle, attached: boolean) => void,
	): Promise<RuntimeHandle | null> {
		const { session, runtimeId, controller } = this;
		this.acquiring = forSession(session.sessionId, async () => {
			if (controller.signal.aborted) return null;
			const port = getRuntimePort();
			let handle: RuntimeHandle | null | undefined;
			if (!takeover) {
				try {
					handle = await port.open(session, runtimeId);
				} catch (error) {
					if (controller.signal.aborted) return null;
					if (!isAlreadyOpen(error)) throw error;
				}
			}

			handle ??= await port.reattach?.(session.sessionId);
			// The previous worker could finish closing between the refusal and the snapshot.
			if (!handle && !takeover && !controller.signal.aborted) {
				handle = await port.open(session, runtimeId);
			}
			if (!handle) throw new Error("宿主未持有该会话，请重新打开。");
			this.handle = handle;
			if (
				controller.signal.aborted ||
				(handle.snapshot && handle.snapshot.sessionId !== session.sessionId)
			) {
				await handle.close();
				this.handle = null;
				if (!controller.signal.aborted) throw new Error("会话信息不匹配，请重新打开。");
				return null;
			}
			install(handle, takeover || !!handle.snapshot);
			return handle;
		});
		return this.acquiring;
	}

	close(waitForOpen = true): Promise<void> {
		if (this.closing) return this.closing;
		const handle = this.handle;
		// Retain a rejected handle so retry can repeat the actual IPC. Even a
		// late open must release its host slot before we report a successful stop.
		const result = handle
			? track(this.session.sessionId, handle.close())
			: waitForOpen && this.acquiring
				? this.acquiring.then(
						() => undefined,
						(error: unknown) => {
							if (this.handle) throw error;
						},
					)
				: Promise.resolve();
		this.closing = result.then(
			() => {
				this.handle = null;
			},
			(error: unknown) => {
				this.closing = null;
				throw error;
			},
		);
		this.controller.abort();
		return this.closing;
	}
}
