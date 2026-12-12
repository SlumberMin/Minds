/**
 * Where a session's events come from: the file on disk, and the live handle.
 *
 * Both stay outside the store so the store only decides what to paint, and
 * tests can drive either side without a React tree.
 */
import type { RuntimeEvent, RuntimeHandle, SessionRef } from "@minds/runtime-contract";
import {
	type ConversationState,
	initialConversationState,
	reduceConversation,
} from "./conversation-state";
import * as sessionCache from "./session-state-cache";

/**
 * Drain a handle's batches until it ends, is aborted, or another session takes
 * over.
 *
 * `onEnded` runs on every exit path, so the caller can drop the handle it no
 * longer holds. An aborted drain is not an error; anything else is.
 */
export async function consumeBatches(
	handle: RuntimeHandle,
	controller: AbortController,
	isCurrent: () => boolean,
	apply: (event: RuntimeEvent) => void,
	onEnded: () => void,
	onGap?: () => void,
): Promise<void> {
	try {
		for await (const batch of handle.events(controller.signal)) {
			if (!isCurrent() || controller.signal.aborted) return;
			for (const event of batch.events) {
				apply(event);
				// The host could not fill a gap: the file on disk is the authority.
				if (isReplayGap(event)) onGap?.();
			}
			await handle.ack(batch.seq);
		}
	} catch (error) {
		if (!controller.signal.aborted) {
			throw error;
		}
	} finally {
		onEnded();
	}
}

/**
 * Missed events the host can no longer replay: repaint the transcript from the
 * file, keeping the live phase. Later events keep folding on top. A session
 * switched away from in the meantime is left alone.
 */
type SetConversationState = (
	patch: Partial<ConversationState> | ((state: ConversationState) => Partial<ConversationState>),
) => void;

/**
 * Reset the transcript and paint it from the session file (or the cache).
 *
 * The reset is synchronous, so a switched-to session never shows the previous
 * one's messages; the file read that follows takes milliseconds where a
 * runtime boot takes seconds. If the session was cached, its state is
 * restored directly instead of reading from disk. A switch during the read
 * must not be painted over by the older session's transcript.
 */
export async function paintSessionFromDisk(
	session: SessionRef,
	set: SetConversationState,
	isCurrentSession: (sessionId: string) => boolean,
): Promise<void> {
	const cached = sessionCache.getCachedState(session.sessionId);
	if (cached) {
		set(() => ({
			...cached,
			sessionId: session.sessionId,
			cwd: session.cwd ?? null,
			phase: "opening",
		}));
		return;
	}
	set(() => ({
		...initialConversationState,
		sessionId: session.sessionId,
		cwd: session.cwd ?? null,
		phase: "opening",
	}));
	const transcript = await readOfflineTranscript(session.sessionId);
	if (transcript === null) return;
	if (!isCurrentSession(session.sessionId)) return;
	set({ ...transcript, phase: "opening" });
}

export async function repaintFromDisk(
	currentId: () => string | null,
	set: (patch: Partial<ConversationState>) => void,
): Promise<void> {
	const id = currentId();
	const transcript = id ? await readOfflineTranscript(id) : null;
	if (transcript && currentId() === id) set(transcript);
}

/** The notice the bridge inserts when the host's log no longer covers a gap. */
export function isReplayGap(event: RuntimeEvent): boolean {
	return event.type === "notice" && event.notice.code === "replay.incomplete";
}

/**
 * The session the shell still holds after a webview reload, or `null` when it
 * holds none.
 *
 * The reload lost the working directory, and the runtime needs it to reopen this
 * session later; the index on disk still knows it. An unreadable index must not
 * cost the live stream, so it degrades to "no directory known" rather than
 * failing the recovery.
 */
export async function resolveOpenSession(): Promise<SessionRef | null> {
	const { isTauriHost, listOpenSessions, listSessions } = await import("../../../bridge");
	if (!isTauriHost) return null;
	const ids = await listOpenSessions();
	const sessionId = ids[0];
	if (!sessionId) return null;
	const summaries = await listSessions().catch(() => []);
	const summary = summaries.find((entry) => entry.id === sessionId);
	return { sessionId, cwd: summary?.cwd ?? null, title: summary?.title ?? null };
}

/**
 * Fold the session file into a transcript, or `null` when there is nothing to
 * paint.
 *
 * Resolves as soon as the file has been read, which is what makes switching
 * sessions feel immediate: nothing here waits for a process to start. A failure
 * is silent by design — the runtime is about to provide the same transcript, and
 * a read error should not be the first thing the user sees on a new session.
 */
export async function readOfflineTranscript(
	sessionId: string,
): Promise<Partial<ConversationState> | null> {
	try {
		const { isTauriHost, readSessionHistory } = await import("../../../bridge");
		if (!isTauriHost) return null;
		const history = await readSessionHistory(sessionId);
		if (history.events.length === 0) return null;
		let next = initialConversationState;
		for (const event of history.events) next = reduceConversation(next, event);
		return {
			messages: next.messages,
			toolCalls: next.toolCalls,
			turns: next.turns,
			currentTurnId: next.currentTurnId,
			nextSeq: next.nextSeq,
			notices: next.notices,
			nextNoticeId: next.nextNoticeId,
			usage: next.usage,
		};
	} catch {
		// Left to the live runtime.
		return null;
	}
}
