/**
 * Per-session state cache for the conversation store.
 *
 * When the user switches away from a session, its transcript, notices and
 * turn timing are saved here. Switching back restores them
 * instead of repainting from disk, so the transcript appears instantly.
 * Entries are evicted on close or when the cache is full.
 */
import { type ConversationState, initialConversationState } from "./conversation-state";

const MAX_CACHED_SESSIONS = 20;

const cache = new Map<string, ConversationState>();

/** Save the state for a session, evicting the oldest entry if the cache is full. */
export function saveState(sessionId: string, state: ConversationState): void {
	if (
		!state.messages.length &&
		!state.turns.length &&
		!state.toolCalls.length &&
		!state.usage.turns
	) {
		cache.delete(sessionId);
		return;
	}
	// The store also contains callbacks bound to a particular connection.
	// Restore transcript data only. Old approval cards cannot be answered on a new handle.
	cache.set(sessionId, {
		...initialConversationState,
		messages: state.messages,
		toolCalls: state.toolCalls,
		turns: state.turns,
		nextSeq: state.nextSeq,
		usage: state.usage,
		notices: state.notices,
		nextNoticeId: state.nextNoticeId,
		sessionTitle: state.sessionTitle,
		branchOverrides: state.branchOverrides,
	});
	if (cache.size > MAX_CACHED_SESSIONS) {
		const firstKey = cache.keys().next().value;
		if (firstKey !== undefined) {
			cache.delete(firstKey);
		}
	}
}

/** Read the cached state for a session, if any. */
export function getCachedState(sessionId: string): ConversationState | undefined {
	return cache.get(sessionId);
}

/** Remove a session from the cache (on close). */
export function evictState(sessionId: string): void {
	cache.delete(sessionId);
}
