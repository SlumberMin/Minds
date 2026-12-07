import { describe, expect, it } from "vitest";
import { MESSAGE_WINDOW_STEP, windowOf } from "./message-window";

describe("windowOf", () => {
	it("returns the trailing slice and hides the rest", () => {
		const items = Array.from({ length: 120 }, (_, index) => index);
		const { window, hidden } = windowOf(items, MESSAGE_WINDOW_STEP);
		expect(hidden).toBe(70);
		expect(window).toHaveLength(50);
		expect(window[0]).toBe(70);
		expect(window.at(-1)).toBe(119);
	});

	it("hides nothing when the list fits the window", () => {
		const { window, hidden } = windowOf([1, 2, 3], MESSAGE_WINDOW_STEP);
		expect(hidden).toBe(0);
		expect(window).toEqual([1, 2, 3]);
	});

	it("never asks for a negative slice on an empty list", () => {
		const { window, hidden } = windowOf([], 10);
		expect(hidden).toBe(0);
		expect(window).toEqual([]);
	});
});
