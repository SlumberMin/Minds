/**
 * A one-shot request to show the welcome tour again.
 *
 * Settings can ask for a replay while the user is already looking at it, but
 * the tour's "seen" flag in localStorage is only read by the setup shell —
 * and that shell is gone once setup is complete. Clearing the flag alone
 * would do nothing, so the request travels through this store and the app
 * shell shows the tour until the request is consumed.
 */
import { create } from "zustand";

interface TourReplayState {
	/** Whether a replay is pending, or `null`-equivalent `false` when none. */
	requested: boolean;
	request: () => void;
	clear: () => void;
}

export const useTourReplayStore = create<TourReplayState>()((set) => ({
	requested: false,
	request: () => set({ requested: true }),
	clear: () => set({ requested: false }),
}));
