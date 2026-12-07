import { describe, expect, it } from "vitest";
import type { ModelEntry } from "../bridge";
import { filterModels, groupModels, isCurrent } from "./model-picker-model";

const model = (provider: string, id: string, name = id): ModelEntry => ({
	provider,
	kind: "chat",
	id,
	selector: `${provider}/${id}`,
	name,
	contextWindow: null,
	maxTokens: null,
	reasoning: false,
	thinking: [],
	input: ["text"],
	pricingStatus: null,
});

const gpt5 = model("openai", "gpt-5", "GPT-5");
const gpt5Mini = model("openai", "gpt-5-mini", "GPT-5 mini");
const opus = model("anthropic", "opus", "Opus");
const catalog = [gpt5, gpt5Mini, opus];

describe("filterModels", () => {
	it("returns the catalog order when the query is blank", () => {
		expect(filterModels(catalog, "   ")).toEqual(catalog);
	});

	it("matches name, id, selector and provider case-insensitively", () => {
		expect(filterModels(catalog, "MINI").map((item) => item.id)).toEqual(["gpt-5-mini"]);
		expect(filterModels(catalog, "OPENAI")).toHaveLength(2);
		expect(filterModels(catalog, "anthropic/opus")).toHaveLength(1);
		expect(filterModels(catalog, "gpt-5")).toHaveLength(2);
	});

	it("returns nothing for an unknown query", () => {
		expect(filterModels(catalog, "nope")).toEqual([]);
	});
});

describe("groupModels", () => {
	it("preserves catalog order and groups by provider", () => {
		expect(groupModels(catalog)).toEqual([
			{ provider: "openai", models: [gpt5, gpt5Mini] },
			{ provider: "anthropic", models: [opus] },
		]);
	});
});

describe("isCurrent", () => {
	it("compares the runtime's provider and id, not the display name", () => {
		expect(isCurrent({ provider: "openai", modelId: "gpt-5", modelName: "Other" }, gpt5)).toBe(
			true,
		);
		expect(isCurrent({ provider: "openai", modelId: "opus", modelName: "Opus" }, gpt5)).toBe(false);
		expect(isCurrent(null, gpt5)).toBe(false);
	});
});
