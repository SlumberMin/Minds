/**
 * Conversation store: owns one open session and applies batches to the pure
 * reducer. The UI only reads from here. Session lifecycle notes:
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
import { useCapabilityStore } from "./capability-store";
import { armConnectWatchdog, clearConnectWatchdog, phaseFromSnapshot } from "./connect-watchdog";
import {
	type ConversationState,
	initialConversationState,
	reduceConversation,
	removeRequest,
} from "./conversation-state";
import { getRuntimePort } from "./runtime-port";
import * as stream from "./session-stream";

const { consumeBatches, readOfflineTranscript, repaintFromDisk, resolveOpenSession } = stream;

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

export const useConversationStore = create<ConversationStore>()((set) => {
	const apply = (event: RuntimeEvent): void => {
		// The host clock is passed in, not read inside the reducer: the runtime
		// reports no timing, so what the UI shows as a duration is measured
		// here and labelled as observed.
		set((state) => {
			const next = reduceConversation(state, event, Date.now());
			return event.type === "bound" && event.session.cwd !== null
				? { ...next, cwd: event.session.cwd }
				: next;
		});
	};

	/** Drain a handle until it ends, is aborted, or another session takes over. */
	const startStream = (handle: RuntimeHandle, onEnded: () => void): void => {
		const controller = new AbortController();
		activeController = controller;
		void consumeBatches(
			handle,
			controller,
			() => activeHandle === handle,
			apply,
			() => {
				// A session that was replaced already lost its controller; only the
				// one still held may report that its stream is over.
				if (activeController !== controller) return;
				activeController = null;
				onEnded();
			},
			() => void repaintFromDisk(() => useConversationStore.getState().sessionId, set),
		).catch((error: unknown) => {
			set({
				phase: "failed",
				error: error instanceof Error ? error.message : String(error),
			});
		});
	};

	/**
	 * Reset the transcript and paint it from the session file.
	 *
	 * The reset is synchronous, so a switched-to session never shows the previous
	 * one's messages; the file read that follows takes milliseconds where a
	 * runtime boot takes seconds.
	 */
	const paintFromDisk = async (session: SessionRef): Promise<void> => {
		set(() => ({
			...initialConversationState,
			sessionId: session.sessionId,
			cwd: session.cwd ?? null,
			phase: "opening",
		}));
		const transcript = await readOfflineTranscript(session.sessionId);
		if (transcript === null) return;
		set({ ...transcript, phase: "opening" });
	};

	/**
	 * Ask the host what it thinks when a session never reports a binding.
	 *
	 * A session the host has already bound is recovered from its own state; one
	 * that is gone, stopped, or still unbound becomes an error the user can retry
	 * instead of a spinner that never ends.
	 */
	const watchBinding = (session: SessionRef, handle: RuntimeHandle): void => {
		armConnectWatchdog(
			session,
			() => activeHandle === handle && useConversationStore.getState().phase === "opening",
			(snapshot) => {
				if (snapshot === null) {
					set({ phase: "failed", error: "宿主没有持有这个会话，重新打开试试。" });
					return;
				}
				if (snapshot.status === "ready") {
					set((state) => ({
						phase: "ready",
						cwd: snapshot.cwd ?? state.cwd,
						sessionTitle: snapshot.title ?? state.sessionTitle,
						model: snapshot.model ?? state.model,
						error: null,
					}));
					return;
				}
				set({
					phase: "failed",
					error:
						snapshot.status === "starting"
							? "AI 引擎已启动，但一直没有绑定这个会话。重新打开试试。"
							: "这个会话已经停止，重新打开试试。",
				});
			},
		);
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
	const attachDirect = async (session: SessionRef): Promise<void> => {
		const handle = await getRuntimePort().reattach?.(session.sessionId);
		if (!handle) throw new Error("runtime 未持有该对话，无法接回");
		activeHandle = handle;
		activeSession = session;
		activeRuntimeId = "omp";
		opening = null;
		clearConnectWatchdog();
		useCapabilityStore.getState().setCapabilities(handle.descriptor.capabilities);
		// A takeover resumes from a session whose binding was broadcast before this
		// renderer existed, so what it is comes from the host's snapshot rather
		// than from an event that is no longer coming.
		const snapshot = handle.snapshot ?? null;
		const phase = snapshot === null ? "ready" : phaseFromSnapshot(snapshot);
		set(() => ({
			sessionId: session.sessionId,
			cwd: snapshot?.cwd ?? session.cwd,
			sessionTitle: snapshot?.title ?? session.title,
			model: snapshot?.model ?? null,
			phase,
			error: phase === "failed" ? "这个会话已经停止，重新打开试试。" : null,
			stopReason: null,
		}));
		startStream(handle, () => {
			if (activeHandle === handle) activeHandle = null;
		});
		if (phase === "opening") watchBinding(session, handle);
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
				useCapabilityStore.getState().setCapabilities(handle.descriptor.capabilities);
				// The transcript may already be on screen from the file read. Only
				// fall back to "connecting" when there is nothing to show yet, so
				// switching to a session with history never flashes an empty pane.
				set((state) => ({
					phase: state.messages.length > 0 ? state.phase : "opening",
					error: null,
					stopReason: null,
					sessionId: session.sessionId,
				}));
				startStream(handle, () => {
					// The runtime finished its stream: drop the handle so the next
					// send reopens instead of submitting into a dead channel.
					if (activeHandle === handle) activeHandle = null;
				});
				watchBinding(session, handle);
			} catch (error) {
				// A reload leaves the shell holding the session; opening again is
				// refused, and taking the stream back is the correct reaction.
				if (isAlreadyOpen(error)) {
					try {
						await attachDirect(session);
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
		cwd: null,

		open: async (session, runtimeId) => {
			// Refresh the target even when a handle is already live, so a later
			// `retry` reopens *this* session rather than the previous one.
			activeSession = session;
			activeRuntimeId = runtimeId;
			if (activeHandle) return;

			// Paint the transcript from disk first. A session file already holds its
			// messages, so this is a file read (~ms) instead of the ~1.3 s a runtime
			// takes to boot and answer `get_messages`. The runtime attaches after.
			await paintFromDisk(session);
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
			clearConnectWatchdog();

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
			const session = await resolveOpenSession();
			if (session === null) return false;
			// Paint the transcript from disk first, then take the live stream
			// back — the same two-step as `open`, minus the open.
			await paintFromDisk(session);
			await attachDirect(session);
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
			clearConnectWatchdog();
			const handle = activeHandle;
			activeHandle = null;
			activeSession = null;
			activeRuntimeId = null;
			// With no engine connected there is nothing to gate on; entries stay
			// available until the next engine reports what it can do.
			useCapabilityStore.getState().setCapabilities(null);
			set({ ...initialConversationState, sessionId: null, cwd: null });
			await handle?.close();
		},
	};
});

/** True while a turn is running and can be aborted. */
export function canAbort(state: ConversationState): boolean {
	return state.phase === "streaming" || state.phase === "awaiting-input";
}
