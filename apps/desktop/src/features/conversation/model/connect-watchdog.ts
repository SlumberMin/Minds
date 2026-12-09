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

let pending: ReturnType<typeof setTimeout> | null = null;

export function clearConnectWatchdog(): void {
	if (pending === null) return;
	clearTimeout(pending);
	pending = null;
}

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
): void {
	clearConnectWatchdog();
	const readSnapshot = getRuntimePort().snapshot?.bind(getRuntimePort());
	if (!readSnapshot) return;
	pending = setTimeout(() => {
		pending = null;
		if (!stillWaiting()) return;
		void readSnapshot(session.sessionId)
			.then((snapshot) => {
				if (!stillWaiting()) return;
				resolve(snapshot);
			})
			.catch(() => {
				// The host could not be asked; the event stream stays the source of truth.
			});
	}, CONNECT_WATCHDOG_MS);
}

/** What a snapshot means for a session that has shown nothing yet. */
export function phaseFromSnapshot(snapshot: SessionSnapshot): ConversationPhase {
	if (snapshot.status === "ready") return "ready";
	if (snapshot.status === "starting") return "opening";
	return "failed";
}
