const SEEN_KEY = "minds.onboarding.seen";

export function tourSeen(): boolean {
	try {
		return localStorage.getItem(SEEN_KEY) === "1";
	} catch {
		return true;
	}
}

export function markTourSeen(): void {
	try {
		localStorage.setItem(SEEN_KEY, "1");
	} catch {
		// Storage may be unavailable; the tour simply shows again next time.
	}
}
