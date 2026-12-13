import { expect, it } from "vitest";
import { parseTurnPolicy } from "./turn-policy";

const sample = {
	kind: "review",
	turnId: "t",
	model: null,
	inherited: false,
	expected: [],
	addedTokens: 36,
	capabilities: [],
	sources: [{ name: "repo-map", tokens: 14, kept: 1, dropped: 2 }],
	verdicts: [["TestsPass", "missing", "未运行检查"]],
};

it("retains the evidence status and the selected context budget", () => {
	expect(parseTurnPolicy(null)).toBeNull();
	expect(parseTurnPolicy(sample)?.verdicts[0]?.status).toBe("missing");
	expect(parseTurnPolicy(sample)?.sources[0]?.dropped).toBe(2);
});
it("rejects invented status and malformed context", () => {
	for (const patch of [
		{ inherited: 0 },
		{ model: { provider: "p", modelId: "q", selected: "true" } },
		{ addedTokens: -1 },
		{ sources: [{ name: false }] },
		{ verdicts: [["TestsPass", "ok", ""]] },
	]) {
		expect(() => parseTurnPolicy({ ...sample, ...patch })).toThrow();
	}
});
