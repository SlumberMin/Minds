/**
 * The runtime's own account of the open session: message counts, cost, and
 * context-window pressure.
 *
 * Two surfaces need it — the usage panel shows the whole account, the composer
 * shows only how full the context window is — and one query per component would
 * ask the runtime the same question twice. A failed query stays quiet: the
 * accumulated numbers remain correct for what they cover.
 */
import { useEffect } from "react";
import { create } from "zustand";
import {
	type ContextUsageDto,
	isTauriHost,
	type SessionStatsDto,
	sessionStats,
} from "../../../bridge";

interface SessionStatsState {
	sessionId: string | null;
	stats: SessionStatsDto | null;
	failed: boolean;
	loading: boolean;
	/** Fetch (or join an in-flight fetch for) this session's stats. */
	load: (sessionId: string) => Promise<void>;
}

let inflight: { sessionId: string; promise: Promise<void> } | null = null;

async function fetchStats(
	sessionId: string,
	set: (update: Partial<SessionStatsState>) => void,
	current: () => SessionStatsState,
): Promise<void> {
	try {
		const stats = await sessionStats(sessionId);
		// A session switch mid-query must not paint the old session's numbers.
		if (current().sessionId === sessionId) set({ stats, failed: false, loading: false });
	} catch {
		if (current().sessionId === sessionId) set({ failed: true, loading: false });
	}
}

export const useSessionStatsStore = create<SessionStatsState>()((set, get) => ({
	sessionId: null,
	stats: null,
	failed: false,
	loading: false,

	load: async (sessionId) => {
		if (!isTauriHost) return;
		if (inflight && inflight.sessionId === sessionId) return inflight.promise;
		// Switching sessions must not leave the previous session's context
		// pressure on screen while the new query is in flight.
		const switching = get().sessionId !== sessionId;
		set(
			switching
				? { sessionId, loading: true, stats: null, failed: false }
				: { sessionId, loading: true },
		);
		const promise = fetchStats(sessionId, set, get);
		inflight = { sessionId, promise };
		void promise.finally(() => {
			if (inflight?.promise === promise) inflight = null;
		});
		return promise;
	},
}));

/** Context-window pressure for a session, or `null` when the runtime cannot know. */
export function contextOf(state: SessionStatsState): ContextUsageDto | null {
	return state.stats?.context ?? null;
}

export interface SessionStatsView {
	stats: SessionStatsDto | null;
	failed: boolean;
	loading: boolean;
	/** Re-read the same session, or `null` when there is no session to ask about. */
	refresh: (() => void) | null;
}

/**
 * One session's runtime stats, re-read whenever `trigger` changes.
 *
 * `trigger` is how a caller says "the conversation moved on" — a finished turn
 * changes the context pressure without changing the session id. The answer is
 * only handed back when it belongs to this session: the store is shared with
 * the composer, so its last reply may be about a session this caller has left.
 */
export function useSessionStats(sessionId: string | null, trigger: number): SessionStatsView {
	const load = useSessionStatsStore((state) => state.load);
	const storeSessionId = useSessionStatsStore((state) => state.sessionId);
	const stats = useSessionStatsStore((state) => state.stats);
	const failed = useSessionStatsStore((state) => state.failed);
	const loading = useSessionStatsStore((state) => state.loading);

	// biome-ignore lint/correctness/useExhaustiveDependencies: trigger is the trigger, not a value the body reads
	useEffect(() => {
		if (sessionId) void load(sessionId);
	}, [sessionId, load, trigger]);

	const mine = sessionId !== null && storeSessionId === sessionId;
	return {
		stats: mine ? stats : null,
		failed: mine && failed,
		loading: mine && loading,
		refresh: sessionId ? () => void load(sessionId) : null,
	};
}
