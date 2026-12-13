import { useSyncExternalStore } from "react";

/**
 * How much window there is, in the three tiers the layout is designed for
 * (design doc §12).
 *
 * - `wide`   (≥1440px) — full sidebar, transcript and task details.
 * - `medium` (1200–1439px) — the transcript shares space with both panels.
 * - `narrow` (960–1199px) — a visible context panel takes the sidebar’s place.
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
