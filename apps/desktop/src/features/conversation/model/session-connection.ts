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

/** Each selection gets a fresh owner, even on a return to the same session. */
export class SessionConnection {
	readonly session: SessionRef;
	readonly runtimeId: string;
	readonly controller = new AbortController();
	handle: RuntimeHandle | null = null;
	painted: Promise<void> = Promise.resolve();
	opening: Promise<RuntimeHandle | null> | null = null;
	repainting = false;
	revision = 0;
	submissions = 0;

	constructor(session: SessionRef, runtimeId: string) {
		this.session = session;
		this.runtimeId = runtimeId;
	}

	matches(session: SessionRef, runtimeId: string): boolean {
		return (
			!this.controller.signal.aborted &&
			this.runtimeId === runtimeId &&
			this.session.sessionId === session.sessionId &&
			this.session.workspaceId === session.workspaceId &&
			this.session.cwd === session.cwd
		);
	}

	/** Stop waiting immediately on switch, even if the underlying IPC is still pending. */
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
		return forSession(session.sessionId, async () => {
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
			const attached = !handle;
			handle ??= await port.reattach?.(session.sessionId);
			if (!handle) throw new Error("宿主未持有该会话，请重新打开。");
			if (
				controller.signal.aborted ||
				(handle.snapshot && handle.snapshot.sessionId !== session.sessionId)
			) {
				await handle.close();
				if (!controller.signal.aborted) throw new Error("会话信息不匹配，请重新打开。");
				return null;
			}
			this.handle = handle;
			install(handle, attached);
			return handle;
		});
	}

	close(): Promise<void> {
		const handle = this.handle;
		this.handle = null;
		// The bridge also closes on abort. Start the explicit close first so we
		// retain its real completion promise before allowing a reopen by id.
		const closing = handle ? track(this.session.sessionId, handle.close()) : Promise.resolve();
		this.controller.abort();
		return closing;
	}
}
