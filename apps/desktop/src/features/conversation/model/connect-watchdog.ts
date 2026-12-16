/**
 * The timer that turns an eternal "connecting" into what the host actually
 * holds.
 *
 * A binding that never arrives used to leave the conversation at "connecting"
 * with nothing to wait for. The host keeps its own view of every open session,
 * so a session that is ready is recovered, and one that is gone or stopped
 * becomes an error the user can retry.
 */
import type { SessionRef, SessionSnapshot } from "@minds/runtime-contract";
import type { ConversationPhase } from "./conversation-state";
import { getRuntimePort } from "./runtime-port";

/**
 * How long a session may sit at "connecting" before the host is asked what it
 * thinks. A cold runtime binds in about a second; past this the user is better
 * served by the host's own state — recovered or actionable — than by a spinner.
 */
const CONNECT_WATCHDOG_MS = 10_000;

/**
 * Ask the host about a session that has not reported a binding in time.
 *
 * `stillWaiting` is asked again once the answer arrives: a session that has
 * moved on, or one that was replaced meanwhile, must not be painted from a
 * stale answer.
 */
export function armConnectWatchdog(
	session: SessionRef,
	stillWaiting: () => boolean,
	resolve: (snapshot: SessionSnapshot | null) => void,
): () => void {
	let cancelled = false;
	const cancel = () => {
		cancelled = true;
		clearTimeout(pending);
	};
	const port = getRuntimePort();
	let pending = setTimeout(async () => {
		if (cancelled || !stillWaiting()) return;
		// A missing, rejected or hung snapshot must also end the opening state.
		pending = setTimeout(() => {
			if (!cancelled && stillWaiting()) resolve(null);
			cancel();
		}, 3_000);
		let snapshot: SessionSnapshot | null;
		try {
			snapshot = (await port.snapshot?.(session.sessionId)) ?? null;
		} catch {
			snapshot = null;
		}
		if (cancelled || !stillWaiting()) return;
		cancel();
		resolve(snapshot?.sessionId === session.sessionId ? snapshot : null);
	}, CONNECT_WATCHDOG_MS);
	return cancel;
}

/** What a snapshot means for a session that has shown nothing yet. */
export function phaseFromSnapshot(snapshot: SessionSnapshot): ConversationPhase {
	if (snapshot.status === "ready") return "ready";
	if (snapshot.status === "starting") return "opening";
	return "failed";
}
