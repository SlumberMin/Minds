/**
 * Which commands the user ran recently.
 *
 * The palette puts these first when nothing has been typed, so the entry a
 * person reaches for twice in a row is the first thing they see. Persisted
 * because the habit outlives the window: a launcher that forgets its shortcuts
 * between launches is a launcher that gets reopened from scratch every morning.
 */

/** Where the order lives. */
const KEY = "minds.palette.recent";

/** How many commands are remembered. Beyond this the list stops being a shortcut. */
const LIMIT = 8;

/** The remembered ids, most recent first. Anything unreadable is simply nothing. */
export function recentCommandIds(storage: Pick<Storage, "getItem"> = localStorage): string[] {
	try {
		const raw = storage.getItem(KEY);
		if (!raw) return [];
		const parsed: unknown = JSON.parse(raw);
		if (!Array.isArray(parsed)) return [];
		return parsed
			.filter((item): item is string => typeof item === "string" && item.length > 0)
			.slice(0, LIMIT);
	} catch {
		return [];
	}
}

/** Move a command to the front. */
export function recordCommandUse(
	id: string,
	storage: Pick<Storage, "getItem" | "setItem"> = localStorage,
): void {
	try {
		const next = [id, ...recentCommandIds(storage).filter((item) => item !== id)].slice(0, LIMIT);
		storage.setItem(KEY, JSON.stringify(next));
	} catch {
		// A blocked storage only costs the ordering across restarts.
	}
}
