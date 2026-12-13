import { describe, expect, it } from "vitest";
import {
	distanceFromBottom,
	initialFollowState,
	jumpToLatest,
	STICK_THRESHOLD_PX,
	shouldStick,
	updateFollow,
} from "./scroll-follow";

/** A scroll container whose content is `total` tall and viewport `view` tall. */
function metrics(scrollTop: number, total = 1000, view = 400) {
	return { scrollTop, scrollHeight: total, clientHeight: view };
}

describe("distanceFromBottom", () => {
	it("is zero at the bottom", () => {
		expect(distanceFromBottom(metrics(600))).toBe(0);
	});

	it("counts up as the user scrolls away", () => {
		expect(distanceFromBottom(metrics(500))).toBe(100);
	});

	it("never goes negative when over-scrolled", () => {
		expect(distanceFromBottom(metrics(900))).toBe(0);
	});
});

describe("shouldStick", () => {
	it("follows when exactly at the bottom", () => {
		expect(shouldStick(metrics(600))).toBe(true);
	});

	it("follows within the threshold", () => {
		expect(shouldStick(metrics(600 - STICK_THRESHOLD_PX))).toBe(true);
	});

	it("stops just past the threshold", () => {
		expect(shouldStick(metrics(600 - STICK_THRESHOLD_PX - 1))).toBe(false);
	});
});

describe("updateFollow", () => {
	it("distinguishes large appends, small upward gestures and scrolling back down", () => {
		expect(updateFollow(metrics(600, 2000), "content-grew")).toEqual(initialFollowState);
		const paused = updateFollow(metrics(590), "user-scrolled-up");
		expect(paused.showJump).toBe(true);
		expect(updateFollow(metrics(590, 2000), "content-grew", paused)).toBe(paused);
		expect(updateFollow(metrics(595), "user-scrolled-down", paused)).toEqual(initialFollowState);
		expect(updateFollow(metrics(599.5), "content-grew", paused)).toEqual(initialFollowState);
	});

	it("starts following with no jump button", () => {
		expect(initialFollowState).toEqual({ following: true, showJump: false });
	});

	it("keeps following when content grows and the user is at the bottom", () => {
		const state = updateFollow(metrics(600));
		expect(state.following).toBe(true);
		expect(state.showJump).toBe(false);
	});

	it("stops following when the user scrolls up and offers the jump", () => {
		const state = updateFollow(metrics(0));
		expect(state.following).toBe(false);
		expect(state.showJump).toBe(true);
	});

	it("does not resume following just because content grew", () => {
		// Scrolled up, then a tall message arrives: scrollHeight grows but
		// scrollTop is unchanged, so the user is further from the bottom.
		const afterGrowth = updateFollow(metrics(0, 3000));
		expect(afterGrowth.following).toBe(false);
		expect(afterGrowth.showJump).toBe(true);
	});

	it("resumes following when the user scrolls back down", () => {
		const backDown = updateFollow(metrics(600));
		expect(backDown.following).toBe(true);
		expect(backDown.showJump).toBe(false);
	});
});

describe("jumpToLatest", () => {
	it("re-enables following and hides the button", () => {
		expect(jumpToLatest()).toEqual({ following: true, showJump: false });
	});
});
