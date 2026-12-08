import { useSyncExternalStore } from "react";

/**
 * How much window there is, in the three tiers the layout is designed for
 * (design doc §17).
 *
 * - `wide`   (≥1440px) — four columns: rail, sidebar, transcript, panel.
 * - `medium` (1200–1439px) — the context panel floats over the transcript.
 * - `narrow` (960–1199px) — the session sidebar starts collapsed.
 *
 * Below 960px the window is not supported; the shell sets a minimum size rather
 * than squeezing the transcript into something unreadable.
 */
export type LayoutTier = "wide" | "medium" | "narrow";

const WIDE = "(min-width: 1440px)";
const MEDIUM = "(min-width: 1200px)";

function subscribe(listener: () => void): () => void {
	if (typeof window.matchMedia !== "function") return () => {};
	const wide = window.matchMedia(WIDE);
	const medium = window.matchMedia(MEDIUM);
	wide.addEventListener("change", listener);
	medium.addEventListener("change", listener);
	return () => {
		wide.removeEventListener("change", listener);
		medium.removeEventListener("change", listener);
	};
}

function tier(): LayoutTier {
	if (typeof window.matchMedia !== "function") return "wide";
	if (window.matchMedia(WIDE).matches) return "wide";
	if (window.matchMedia(MEDIUM).matches) return "medium";
	return "narrow";
}

/** `wide` in environments without a viewport — a test or a prerender. */
export function useLayoutTier(): LayoutTier {
	return useSyncExternalStore(subscribe, tier, () => "wide");
}
