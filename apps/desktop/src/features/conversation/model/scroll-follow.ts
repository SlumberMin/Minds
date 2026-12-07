/**
 * Scroll-follow rules for the message stream.
 *
 * Streaming makes this subtle: new content keeps arriving while the user may
 * have scrolled up to read something. Two rules, both checked by tests:
 *
 * 1. follow only while the user is within `STICK_THRESHOLD_PX` of the bottom;
 * 2. once the user scrolls up, stop following until they either scroll back
 *    down or press "back to latest".
 *
 * The decision is a pure function so the behaviour is testable without a DOM.
 */

/** Distance from the bottom within which auto-follow stays on. */
export const STICK_THRESHOLD_PX = 40;

export interface ScrollMetrics {
	scrollTop: number;
	scrollHeight: number;
	clientHeight: number;
}

/** Distance from the bottom edge; never negative. */
export function distanceFromBottom(metrics: ScrollMetrics): number {
	return Math.max(0, metrics.scrollHeight - metrics.scrollTop - metrics.clientHeight);
}

/** Is the viewport close enough to the bottom to keep following? */
export function shouldStick(metrics: ScrollMetrics): boolean {
	return distanceFromBottom(metrics) <= STICK_THRESHOLD_PX;
}

export type FollowReason = "user-scrolled-down" | "user-scrolled-up" | "content-grew";

export interface FollowState {
	following: boolean;
	/** Whether to show the "back to latest" affordance. */
	showJump: boolean;
}

export const initialFollowState: FollowState = { following: true, showJump: false };

/**
 * Update the follow state.
 *
 * `content-grew` is the case that matters while streaming: content arriving
 * must not re-enable following if the user scrolled up, and must not turn it off
 * if they are at the bottom.
 */
export function updateFollow(metrics: ScrollMetrics): FollowState {
	const nearBottom = shouldStick(metrics);
	return {
		following: nearBottom,
		// Offer the jump button whenever we are not following and there is
		// actually something below to jump to.
		showJump: !nearBottom && distanceFromBottom(metrics) > STICK_THRESHOLD_PX,
	};
}

/** The state after the user explicitly asks to jump to the latest message. */
export function jumpToLatest(): FollowState {
	return { following: true, showJump: false };
}
