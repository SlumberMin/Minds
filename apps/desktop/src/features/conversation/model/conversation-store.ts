/**
 * Conversation store: owns one open session and applies batches to the pure
 * reducer. The UI only reads from here.
 */
import type {
	ImageRef,
	RuntimeEvent,
	RuntimeHandle,
	SessionRef,
	UiAnswer,
} from "@minds/runtime-contract";
import { create } from "zustand";
import {
	expressionAnswered,
	feedExpression,
	resetExpression,
} from "../../expression/model/expression.store";
import { useCapabilityStore } from "./capability-store";
import { armConnectWatchdog, clearConnectWatchdog, phaseFromSnapshot } from "./connect-watchdog";
import {
	type ConversationState,
	initialConversationState,
	reduceConversation,
	removeRequest,
} from "./conversation-state";
import { SessionConnection } from "./session-connection";
import * as sessionCache from "./session-state-cache";
import {
	consumeBatches,
	paintSessionFromDisk,
	readOfflineTranscript,
	resolveOpenSession,
} from "./session-stream";
import { finishStreaming } from "./turn-lifecycle";

interface ConversationStore extends ConversationState {
	/** Session id currently bound, or null when nothing is open. */
	sessionId: string | null;
	/**
	 * Working directory of the open session, when the runtime reported one.
	 *
	 * The header shows it as the current workspace. It is `null` for a session
	 * that was opened without a directory — the UI says so rather than
	 * inventing a path.
	 */
	cwd: string | null;
	open: (session: SessionRef, runtimeId: string) => Promise<void>;
	/** Switch sessions without waiting for the old runtime to shut down. */
	switchTo: (session: SessionRef, runtimeId: string) => Promise<void>;
	/** Reopen the last target after a failure, without losing what it was. */
	retry: () => Promise<void>;
	/**
	 * Take back a session the shell still holds (webview reload). Returns
	 * whether one was recovered; `false` means start fresh.
	 */
	recoverExisting: () => Promise<boolean>;
	/** Bound to the selection that requested a change of branch. */
	refreshHistory: () => Promise<void>;
	send: (text: string, images?: ImageRef[]) => Promise<void>;
	abort: () => Promise<void>;
	answer: (answer: UiAnswer) => Promise<void>;
	close: () => Promise<void>;
}

function messageOf(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

export const useConversationStore = create<ConversationStore>()((set, get) => {
	let active: SessionConnection | null = null;
	let recovery: Promise<boolean> | null = null;
	let localMessageSeq = 0;

	const current = (owner: SessionConnection) =>
		active === owner && !owner.controller.signal.aborted;

	const apply = (owner: SessionConnection, event: RuntimeEvent): void => {
		if (!current(owner)) return;
		set((state) => {
			const next = reduceConversation(state, event, Date.now());
			// A rejected prompt can finish without ever receiving a turn id.
			// An error notice during a real turn is not a terminal event.
			if (
				event.type === "notice" &&
				event.notice.level === "error" &&
				state.phase === "streaming" &&
				state.currentTurnId === null &&
				state.messages.at(-1)?.role === "user"
			) {
				return { ...next, phase: "settled", lastTurnStatus: "failed" };
			}
			return event.type === "bound" && event.session.cwd !== null
				? { ...next, cwd: event.session.cwd }
				: next;
		});
		if (current(owner)) feedExpression(event, owner.session.sessionId);
	};

	const fail = (owner: SessionConnection, error: unknown) => {
		if (!current(owner)) return;
		clearConnectWatchdog();
		set((state) => ({
			phase: "failed",
			error: messageOf(error),
			pendingRequests: [],
			messages: finishStreaming(state.messages, null, true),
			currentTurnId: null,
		}));
	};

	const refresh = async (owner: SessionConnection, branchChanged = false): Promise<void> => {
		const id = owner.session.sessionId;
		if (!current(owner)) return;
		sessionCache.evictState(id);
		const revision = ++owner.revision;
		owner.repainting = true;
		const before = get();
		const transcript = await owner.whileActive(readOfflineTranscript(id, branchChanged));
		if (!current(owner) || revision !== owner.revision) return;
		owner.repainting = false;
		const { messages, toolCalls, usage } = get();
		if (messages !== before.messages || toolCalls !== before.toolCalls || usage !== before.usage) {
			return;
		}
		if (transcript) set(transcript);
	};

	const startStream = (owner: SessionConnection, handle: RuntimeHandle): void => {
		const live = () => current(owner) && owner.handle === handle;
		void consumeBatches(
			handle,
			owner.controller,
			live,
			(event) => apply(owner, event),
			() => {
				if (!live()) return;
				owner.handle = null;
				if (get().phase === "opening" || canAbort(get())) {
					fail(owner, "连接已中断，请重新打开对话。");
				}
			},
			() => refresh(owner),
		).catch((error: unknown) => {
			if (!owner.handle) fail(owner, error);
		});
	};

	// Cover the entire connection, including slow history, open and takeover.
	// A snapshot alone cannot accept commands without a live handle.
	const watchBinding = (owner: SessionConnection): void => {
		armConnectWatchdog(
			owner.session,
			() => current(owner) && get().phase === "opening",
			(snapshot) => {
				if (owner.handle && snapshot?.status === "ready") {
					set((state) => ({
						phase: "ready",
						cwd: snapshot.cwd ?? state.cwd,
						sessionTitle: snapshot.title ?? state.sessionTitle,
						model: snapshot.model ?? state.model,
						error: null,
					}));
					return;
				}
				fail(owner, "无法确认会话连接，请重新打开会话。");
				void owner.close().catch(() => undefined);
			},
		);
	};

	const install = (owner: SessionConnection, handle: RuntimeHandle, attached: boolean) => {
		const snapshot = handle.snapshot;
		const phase = snapshot ? phaseFromSnapshot(snapshot) : attached ? "ready" : "opening";
		useCapabilityStore.getState().setCapabilities(handle.descriptor.capabilities);
		if (!current(owner)) return;
		set((state) => ({
			cwd: snapshot?.cwd ?? state.cwd,
			sessionTitle: snapshot?.title ?? state.sessionTitle,
			model: snapshot?.model ?? state.model,
			phase,
			error: phase === "failed" ? "这个会话已经停止，重新打开试试。" : null,
			stopReason: null,
		}));
		if (current(owner)) startStream(owner, handle);
	};

	const ensureOpen = (owner: SessionConnection, takeover = false) => {
		if (!current(owner)) return Promise.resolve(null);
		if (owner.handle) return Promise.resolve(owner.handle);
		if (owner.opening) return owner.opening;
		const work = owner.acquire(takeover, (handle, attached) => install(owner, handle, attached));
		owner.opening = owner
			.whileActive(work)
			.catch((error: unknown) => {
				fail(owner, error);
				return null;
			})
			.finally(() => {
				owner.opening = null;
			});
		return owner.opening;
	};

	/** Retire the selection synchronously. Only a reopen of the same id waits for close. */
	const release = (cache: boolean): Promise<void> => {
		recovery = null;
		clearConnectWatchdog();
		const previous = active;
		active = null;
		if (!previous) return Promise.resolve();
		const id = previous.session.sessionId;
		if (cache && !previous.repainting && previous.submissions === 0) {
			sessionCache.saveState(id, get());
		} else {
			sessionCache.evictState(id);
		}
		const closing = previous.close();
		resetExpression();
		useCapabilityStore.getState().setCapabilities(null);
		return closing;
	};

	const select = (
		ref: SessionRef,
		runtimeId: string,
		mode: "open" | "retry" | "recover" = "open",
	): Promise<void> => {
		// Older entries without a working folder can also arrive via search or the quick launcher.
		const session = ref.cwd !== null && !ref.cwd.trim() ? { ...ref, cwd: null } : ref;
		if (mode === "open" && active?.matches(session, runtimeId) && get().phase !== "failed") {
			return active.painted;
		}
		void release(mode === "open" && active?.session.sessionId !== session.sessionId).catch(
			() => undefined,
		);
		const owner = new SessionConnection(session, runtimeId);
		active = owner;
		watchBinding(owner);
		const commands = actions(owner);
		const paint = paintSessionFromDisk(
			session,
			(patch) =>
				set({
					...patch,
					sessionId: session.sessionId,
					cwd: session.cwd,
					...commands,
				}),
			() => current(owner) && owner.revision === 0,
		);
		owner.painted = owner.whileActive(paint).then(() => {
			if (current(owner)) void ensureOpen(owner, mode === "recover");
		});
		return owner.painted;
	};

	const recoverExisting = (): Promise<boolean> => {
		if (active) return Promise.resolve(true);
		if (recovery) return recovery;
		const lookup = resolveOpenSession()
			.catch((error: unknown) => {
				if (recovery !== lookup) return null;
				throw error;
			})
			.then(async (session) => {
				// A manual selection or close supersedes even a lookup still in flight.
				if (recovery !== lookup) return true;
				if (!session) return false;
				const paint = select(session, "omp", "recover");
				const owner = active;
				await paint;
				if (owner && current(owner)) await owner.opening;
				return true;
			})
			.finally(() => {
				if (recovery === lookup) recovery = null;
			});
		recovery = lookup;
		return lookup;
	};

	// Capture the owner when the UI reads its actions. A callback retained by
	// the previous render cannot act on a new connection, even with the same id.
	const actions = (
		owner: SessionConnection | null,
	): Pick<ConversationStore, "send" | "answer" | "abort" | "refreshHistory" | "retry"> => ({
		retry: async () => {
			if (owner && active === owner) await select(owner.session, owner.runtimeId, "retry");
		},
		refreshHistory: async () => {
			if (owner) await refresh(owner, true);
		},
		send: async (text, images = []) => {
			if (!owner || !current(owner)) return;
			let handle = owner.handle;
			if (!handle) {
				await owner.painted;
				if (!current(owner) || get().phase === "failed") return;
				if (!owner.opening && !owner.handle) {
					set({ phase: "opening" });
					watchBinding(owner);
				}
				handle = await ensureOpen(owner);
			}
			if (!handle || !current(owner) || owner.handle !== handle || get().phase === "failed") return;
			apply(owner, {
				type: "message-updated",
				messageId: `local-${Date.now()}-${++localMessageSeq}`,
				role: "user",
				patch: { appendText: text, status: "complete" },
			});
			if (!current(owner) || owner.handle !== handle) return;
			// Show the wait immediately, without inventing a turn id. Slash commands
			// can complete without a reply, so wait for their actual engine events.
			if (
				!text.trimStart().startsWith("/") &&
				(get().phase === "ready" || get().phase === "settled")
			) {
				set({ phase: "streaming", lastTurnStatus: null });
			}
			if (!current(owner) || owner.handle !== handle) return;
			owner.submissions += 1;
			try {
				await handle.submit({ kind: "prompt", text, images });
			} catch (error) {
				if (owner.handle === handle) fail(owner, error);
			} finally {
				owner.submissions -= 1;
			}
		},

		abort: async () => {
			if (!owner || !current(owner)) return;
			const handle = owner.handle;
			try {
				await handle?.submit({ kind: "abort" });
			} catch (error) {
				if (owner.handle === handle && canAbort(get())) {
					apply(owner, {
						type: "notice",
						notice: {
							level: "error",
							message: `停止请求没有送达，请重试。${messageOf(error)}`,
							code: "stop.failed",
						},
					});
				}
			}
		},

		answer: async (answer) => {
			const handle = owner?.handle;
			if (!owner || !current(owner) || !handle) throw new Error("会话已结束，无法提交回答。");
			await handle.submit({ kind: "answer-ui", answer });
			if (!current(owner) || owner.handle !== handle) return;
			set((state) => removeRequest(state, answer.requestId));
			expressionAnswered();
		},
	});

	return {
		...initialConversationState,
		...actions(null),
		sessionId: null,
		cwd: null,
		open: select,
		switchTo: select,
		recoverExisting,

		close: async () => {
			const closing = release(false);
			set({
				...initialConversationState,
				sessionId: null,
				cwd: null,
				...actions(null),
			});
			await closing;
		},
	};
});

/** True while a turn is running and can be aborted. */
export function canAbort(state: ConversationState): boolean {
	return state.phase === "streaming" || state.phase === "awaiting-input";
}
