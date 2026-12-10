/**
 * Per-session state cache for the conversation store.
 *
 * When the user switches away from a session, its in-memory state (pending
 * requests, notices, turn timing) is saved here. Switching back restores it
 * instead of repainting from disk, so the transcript appears instantly.
 * Entries are evicted on close or when the cache is full.
 */
import type { ConversationState } from "./conversation-state";

const MAX_CACHED_SESSIONS = 20;

const cache = new Map<string, ConversationState>();

/** Save the state for a session, evicting the oldest entry if the cache is full. */
export function saveState(sessionId: string, state: ConversationState): void {
	if (state.messages.length === 0 && state.turns.length === 0) return;
	cache.set(sessionId, { ...state });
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
