/**
 * Where a session's events come from: the file on disk, and the live handle.
 *
 * Both stay outside the store so the store only decides what to paint, and
 * tests can drive either side without a React tree.
 */
import type { RuntimeEvent, RuntimeHandle, SessionRef } from "@minds/runtime-contract";
import { isTauriHost, listOpenSessions, listSessions, readSessionHistory } from "../../../bridge";
import {
	type ConversationState,
	initialConversationState,
	reduceConversation,
} from "./conversation-state";
import { turnUsageOf } from "./usage-state";

/** Turn ids can restart on reconnect. Deduplicate reports only within one source. */
function measuredAlready(event: RuntimeEvent, measured: Set<string>): boolean {
	if (event.type !== "turn-yielded" || !event.usage) return false;
	if (measured.has(event.turnId)) return true;
	measured.add(event.turnId);
	return false;
}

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
	onGap?: () => Promise<void>,
): Promise<void> {
	const measured = new Set<string>();
	try {
		for await (const batch of handle.events(controller.signal)) {
			if (!isCurrent() || controller.signal.aborted) return;
			for (const event of batch.events) {
				if (!isCurrent() || controller.signal.aborted) return;
				if (measuredAlready(event, measured)) continue;
				apply(event);
				// The host could not fill a gap: the file on disk is the authority.
				if (isReplayGap(event)) await onGap?.();
			}
			if (isCurrent() && !controller.signal.aborted) await handle.ack(batch.seq);
		}
	} catch (error) {
		if (!controller.signal.aborted) {
			throw error;
		}
	} finally {
		onEnded();
	}
}

/** The notice the bridge inserts when the host's log no longer covers a gap. */
export function isReplayGap(event: RuntimeEvent): boolean {
	return event.type === "notice" && event.notice.code === "replay.incomplete";
}

/** After a webview reload each host-owned session needs its own listener. */
export async function resolveOpenSessions(): Promise<SessionRef[]> {
	if (!isTauriHost) return [];
	const ids = await listOpenSessions();
	if (!ids.length) return [];
	const summaries = await listSessions().catch(() => []);
	return ids.map((sessionId) => {
		const summary = summaries.find((entry) => entry.id === sessionId);
		return { sessionId, cwd: summary?.cwd ?? null, title: summary?.title ?? null };
	});
}

/**
 * Fold one disk snapshot. Usage is a cumulative report and can be present
 * even when there is no visible message (e.g. a usage-only assistant record).
 * It replaces event totals without inventing a turn in the trend chart.
 */
export async function readOfflineTranscript(
	sessionId: string,
	allowEmpty = false,
): Promise<Partial<ConversationState> | null> {
	try {
		if (!isTauriHost) return null;
		const history = await readSessionHistory(sessionId);
		if (!allowEmpty && history.events.length === 0 && !history.usage) return null;
		let next = initialConversationState;
		const measured = new Set<string>();
		for (const event of history.events) {
			if (!measuredAlready(event, measured)) next = reduceConversation(next, event);
		}
		return {
			messages: next.messages,
			toolCalls: next.toolCalls,
			turns: next.turns,
			currentTurnId: next.currentTurnId,
			nextSeq: next.nextSeq,
			notices: next.notices,
			nextNoticeId: next.nextNoticeId,
			usage: history.usage
				? {
						...turnUsageOf(history.usage),
						turns: Math.max(1, next.usage.turns),
						history: next.usage.history,
					}
				: next.usage,
		};
	} catch {
		// A missing or unreadable file must not prevent opening the live session.
		return null;
	}
}
