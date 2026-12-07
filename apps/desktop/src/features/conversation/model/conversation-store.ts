/**
 * Conversation store: owns one open session and applies batches to the pure
 * reducer. The UI only reads from here.
 *
 * Session lifecycle notes:
 * - `open()` is idempotent and safe under React StrictMode double-invocation;
 * - when the runtime ends its event stream (script finished, process exited),
 *   the store keeps the transcript and transparently reopens on the next send,
 *   so the demo never turns into a dead input box.
 */

import type {
	HostCommand,
	ImageRef,
	RuntimeEvent,
	RuntimeHandle,
	SessionRef,
	UiAnswer,
} from "@minds/runtime-contract";
import { create } from "zustand";
import {
	type ConversationState,
	initialConversationState,
	reduceConversation,
	removeRequest,
} from "./conversation-state";
import { getRuntimePort } from "./runtime-port";

interface ConversationStore extends ConversationState {
	/** Session id currently bound, or null when nothing is open. */
	sessionId: string | null;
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
	send: (text: string, images?: ImageRef[]) => Promise<void>;
	abort: () => Promise<void>;
	answer: (answer: UiAnswer) => Promise<void>;
	close: () => Promise<void>;
}

/** Session currently held by this store, kept outside React state. */
let activeHandle: RuntimeHandle | null = null;
let activeController: AbortController | null = null;
let activeSession: SessionRef | null = null;
let activeRuntimeId: string | null = null;
/** In-flight open, so concurrent callers (StrictMode) share one handle. */
let opening: Promise<void> | null = null;

/** The shell refusing to open a session it already holds, after a reload. */
function isAlreadyOpen(error: unknown): boolean {
	return (
		error instanceof Error && (error as Error & { code?: string }).code === "session-already-open"
	);
}

/**
 * Reset the transcript and paint it from the session file.
 *
 * Resolves as soon as the file has been read, which is what makes switching
 * sessions feel immediate: nothing here waits for a process to start. A failure
 * is silent by design — the runtime is about to provide the same transcript, and
 * a read error should not be the first thing the user sees on a new session.
 */
async function loadOfflineHistory(
	sessionId: string,
	set: (update: (state: ConversationStore) => Partial<ConversationStore>) => void,
): Promise<void> {
	set(() => ({ ...initialConversationState, sessionId, phase: "opening" }));
	try {
		const { isTauriHost, readSessionHistory } = await import("../../../bridge");
		if (!isTauriHost) return;
		const history = await readSessionHistory(sessionId);
		if (history.events.length === 0) return;
		set((state) => {
			let next: ConversationState = state;
			for (const event of history.events) next = reduceConversation(next, event);
			return {
				messages: next.messages,
				toolCalls: next.toolCalls,
				notices: next.notices,
				nextNoticeId: next.nextNoticeId,
				usage: next.usage,
				phase: "opening",
			};
		});
	} catch {
		// Left to the live runtime.
	}
}

async function consume(
	handle: RuntimeHandle,
	apply: (event: RuntimeEvent) => void,
	onEnded: () => void,
) {
	const controller = new AbortController();
	activeController = controller;
	try {
		for await (const batch of handle.events(controller.signal)) {
			for (const event of batch.events) {
				apply(event);
			}
			await handle.ack(batch.seq);
		}
	} catch (error) {
		if (!controller.signal.aborted) {
			throw error;
		}
	} finally {
		if (activeController === controller) {
			activeController = null;
			onEnded();
		}
	}
}

export const useConversationStore = create<ConversationStore>()((set) => {
	const apply = (event: RuntimeEvent): void => {
		set((state) => reduceConversation(state, event));
	};

	/**
	 * Bind a handle the shell already owns, without opening the session again.
	 *
	 * After a webview reload the runtime process, its pump and the event
	 * broadcast are still alive; only the renderer's state is gone. A reattach
	 * handle works on the session id alone, so this picks the stream back up
	 * where it is — the transcript painted from the file plus whatever the
	 * runtime reports from here on.
	 */
	const attachDirect = async (sessionId: string): Promise<void> => {
		const handle = await getRuntimePort().reattach?.(sessionId);
		if (!handle) throw new Error("runtime 未持有该对话，无法接回");
		activeHandle = handle;
		activeSession = { sessionId, cwd: null, title: null };
		activeRuntimeId = "omp";
		opening = null;
		set(() => ({ sessionId, phase: "ready", error: null, stopReason: null }));
		void consume(handle, apply, () => {
			if (activeHandle === handle) activeHandle = null;
		}).catch((error: unknown) => {
			set({
				phase: "failed",
				error: error instanceof Error ? error.message : String(error),
			});
		});
	};

	/** Open the session if no live handle is held; resolves when connected. */
	const ensureOpen = async (session: SessionRef, runtimeId: string): Promise<void> => {
		if (activeHandle) return;
		if (opening) return opening;

		opening = (async () => {
			try {
				const handle = await getRuntimePort().open(session, runtimeId);
				activeHandle = handle;
				activeSession = session;
				activeRuntimeId = runtimeId;
				// The transcript may already be on screen from the file read. Only
				// fall back to "connecting" when there is nothing to show yet, so
				// switching to a session with history never flashes an empty pane.
				set((state) => ({
					phase: state.messages.length > 0 ? state.phase : "opening",
					error: null,
					stopReason: null,
					sessionId: session.sessionId,
				}));
				void consume(handle, apply, () => {
					// The runtime finished its stream: drop the handle so the next
					// send reopens instead of submitting into a dead channel.
					if (activeHandle === handle) activeHandle = null;
				}).catch((error: unknown) => {
					set({
						phase: "failed",
						error: error instanceof Error ? error.message : String(error),
					});
				});
			} catch (error) {
				// A reload leaves the shell holding the session; opening again is
				// refused, and taking the stream back is the correct reaction.
				if (isAlreadyOpen(error)) {
					try {
						await attachDirect(session.sessionId);
						return;
					} catch (reattachError) {
						set({
							phase: "failed",
							error: reattachError instanceof Error ? reattachError.message : String(reattachError),
						});
						throw reattachError;
					}
				}
				set({
					phase: "failed",
					error: error instanceof Error ? error.message : String(error),
				});
				throw error;
			} finally {
				opening = null;
			}
		})();

		return opening;
	};

	return {
		...initialConversationState,
		sessionId: null,

		open: async (session, runtimeId) => {
			// Refresh the target even when a handle is already live, so a later
			// `retry` reopens *this* session rather than the previous one.
			activeSession = session;
			activeRuntimeId = runtimeId;
			if (activeHandle) return;

			// Paint the transcript from disk first. A session file already holds its
			// messages, so this is a file read (~ms) instead of the ~1.3 s a runtime
			// takes to boot and answer `get_messages`. The runtime attaches after.
			await loadOfflineHistory(session.sessionId, set);
			// Deliberately not awaited by callers that only care about what is on
			// screen: attaching is background work, and `send` awaits the same
			// promise through `ensureOpen` when it actually needs the channel.
			void ensureOpen(session, runtimeId).catch(() => {
				// `ensureOpen` already recorded the failure in state.
			});
		},

		/**
		 * Switch to a session, painting it before anything else.
		 *
		 * Different from `open`: a live handle for the previous session is torn
		 * down *after* the new transcript is on screen, so the user never waits
		 * on a process shutdown to see the conversation they clicked.
		 */
		switchTo: async (session, runtimeId) => {
			const previous = activeHandle;
			const previousController = activeController;
			// Drop the old handle synchronously so `ensureOpen` does not see it.
			activeHandle = null;
			activeController = null;
			activeSession = session;
			activeRuntimeId = runtimeId;
			opening = null;

			await useConversationStore.getState().open(session, runtimeId);

			// Tear the old runtime down in the background: `close` is a shutdown
			// request, and nothing on the new session waits for it.
			previousController?.abort();
			void previous?.close().catch(() => {
				// The old runtime is gone either way; a failed shutdown must not
				// surface as an error in the session the user just opened.
			});
		},

		retry: async () => {
			// The last target survives a failure, so retrying asks the same
			// runtime for the same session instead of inventing a new one.
			const session = activeSession;
			const runtimeId = activeRuntimeId;
			if (!session || !runtimeId) return;
			await useConversationStore.getState().close();
			await useConversationStore.getState().open(session, runtimeId);
		},

		recoverExisting: async () => {
			const { isTauriHost, listOpenSessions } = await import("../../../bridge");
			if (!isTauriHost) return false;
			const ids = await listOpenSessions();
			const sessionId = ids[0];
			if (!sessionId) return false;
			// Paint the transcript from disk first, then take the live stream
			// back — the same two-step as `open`, minus the open.
			await loadOfflineHistory(sessionId, set);
			await attachDirect(sessionId);
			return true;
		},

		send: async (text, images = []) => {
			const userEvent: RuntimeEvent = {
				type: "message-updated",
				messageId: `local-${Date.now()}`,
				role: "user",
				patch: { appendText: text, status: "complete" },
			};
			apply(userEvent);

			if (!activeHandle && activeSession && activeRuntimeId) {
				try {
					await ensureOpen(activeSession, activeRuntimeId);
				} catch {
					return;
				}
			}
			const handle = activeHandle;
			if (!handle) return;

			const command: HostCommand = { kind: "prompt", text, images };
			try {
				await handle.submit(command);
			} catch (error) {
				set({
					phase: "failed",
					error: error instanceof Error ? error.message : String(error),
				});
			}
		},

		abort: async () => {
			await activeHandle?.submit({ kind: "abort" });
		},

		answer: async (answer) => {
			const handle = activeHandle;
			if (!handle) {
				throw new Error("会话已结束，无法提交回答。");
			}
			// Submit first, then drop the card: if the runtime rejected the answer
			// the request is still pending and the card must stay answerable.
			await handle.submit({ kind: "answer-ui", answer });
			set((state) => removeRequest(state, answer.requestId));
		},

		close: async () => {
			activeController?.abort();
			activeController = null;
			const handle = activeHandle;
			activeHandle = null;
			activeSession = null;
			activeRuntimeId = null;
			set({ ...initialConversationState, sessionId: null });
			await handle?.close();
		},
	};
});

/** True while a turn is running and can be aborted. */
export function canAbort(state: ConversationState): boolean {
	return state.phase === "streaming" || state.phase === "awaiting-input";
}
