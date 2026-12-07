import { describe, expect, it } from "vitest";
import { parseSessionStats } from "./runtime-query";

const valid = {
	sessionId: "sess-1",
	userMessages: 3,
	assistantMessages: 4,
	toolCalls: 7,
	toolResults: 7,
	totalMessages: 14,
	inputTokens: 100,
	outputTokens: 20,
	cacheReadTokens: 300,
	cacheWriteTokens: 40,
	totalTokens: 460,
	reasoningTokens: 5,
	premiumRequests: 1.5,
	cost: 0.25,
	context: { tokens: 460, contextWindow: 200000, percent: 0.23 },
};

describe("parseSessionStats", () => {
	it("keeps every field in place, including the context block", () => {
		expect(parseSessionStats(valid)).toEqual(valid);
	});

	it("accepts an absent context as null", () => {
		expect(parseSessionStats({ ...valid, context: null }).context).toBeNull();
	});

	it("rejects a non-numeric field instead of coercing", () => {
		expect(() => parseSessionStats({ ...valid, totalTokens: "460" })).toThrow(
			"session stats.totalTokens",
		);
	});

	it("rejects a malformed context entry", () => {
		expect(() => parseSessionStats({ ...valid, context: { tokens: 1 } })).toThrow(
			"session stats.context",
		);
	});

	it("rejects a non-object payload", () => {
		expect(() => parseSessionStats("nope")).toThrow("expected an object");
	});
});
