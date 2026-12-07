import { describe, expect, it } from "vitest";
import { CURATED, coverage, hintFor, isRecommended, labelFor } from "./curated";

describe("curated settings", () => {
	it("recommends only a small, named set", () => {
		// A dump of 688 switches is not a settings page; the point of this list
		// is that it stays short enough to read.
		expect(CURATED.length).toBeGreaterThan(8);
		expect(CURATED.length).toBeLessThan(30);
	});

	it("labels every curated key in Chinese", () => {
		for (const entry of CURATED) {
			expect(entry.label).toMatch(/[\u4e00-\u9fa5]/);
			expect(entry.hint).toMatch(/[\u4e00-\u9fa5]/);
		}
	});

	it("has no duplicate keys", () => {
		expect(new Set(CURATED.map((entry) => entry.key)).size).toBe(CURATED.length);
	});

	it("knows which keys are recommended", () => {
		expect(isRecommended("tools.approvalMode")).toBe(true);
		expect(isRecommended("tui.shimmer")).toBe(false);
	});

	it("returns null for a key it does not describe", () => {
		expect(labelFor("tui.maxFps")).toBeNull();
		expect(hintFor("tui.maxFps")).toBeNull();
	});

	it("states how much is hidden", () => {
		expect(coverage(688)).toContain("688");
	});
});
