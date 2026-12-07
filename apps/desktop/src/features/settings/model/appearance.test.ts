import { describe, expect, it } from "vitest";
import {
	type AppearancePrefs,
	applyAppearance,
	DEFAULT_APPEARANCE,
	parseAppearance,
} from "./appearance";

describe("parseAppearance", () => {
	it("falls back on absent, malformed and wrong-shaped values", () => {
		expect(parseAppearance(null)).toEqual(DEFAULT_APPEARANCE);
		expect(parseAppearance("not-json")).toEqual(DEFAULT_APPEARANCE);
		expect(parseAppearance("[]")).toEqual(DEFAULT_APPEARANCE);
		expect(parseAppearance("{}")).toEqual(DEFAULT_APPEARANCE);
	});

	it("accepts the two valid modes and three strengths", () => {
		expect(parseAppearance('{"glass":"classic","strength":"vivid"}')).toEqual({
			glass: "classic",
			strength: "vivid",
		});
		expect(parseAppearance('{"glass":"liquid","strength":"subtle"}').strength).toBe("subtle");
	});

	it("replaces unknown enum values with defaults", () => {
		expect(parseAppearance('{"glass":"neon","strength":"ultra"}')).toEqual({
			glass: "liquid",
			strength: "balanced",
		});
	});
});

describe("applyAppearance", () => {
	it("writes both attributes so CSS can select the material", () => {
		const root = document.createElement("html");
		const prefs: AppearancePrefs = { glass: "classic", strength: "vivid" };
		applyAppearance(prefs, root);
		expect(root.dataset.glass).toBe("classic");
		expect(root.dataset.glassStrength).toBe("vivid");
	});
});
