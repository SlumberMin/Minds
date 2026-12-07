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
	/** Reopen the last target after a failure, without losing what it was. */
	retry: () => Promise<void>;
	send: (text: string) => Promise<void>;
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
				set({ phase: "opening", error: null, stopReason: null, sessionId: session.sessionId });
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
			if (activeHandle) return;
			try {
				await ensureOpen(session, runtimeId);
			} catch {
				// `ensureOpen` already recorded the failure in state.
			}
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

		send: async (text) => {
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

			const command: HostCommand = { kind: "prompt", text, images: [] };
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
