import { describe, expect, it } from "vitest";
import { parseAgentsSnapshot } from "./agents";

describe("parseAgentsSnapshot", () => {
	it("accepts the shape the adapter emits, including omitted empty arrays", () => {
		const result = parseAgentsSnapshot({
			agents: [
				{
					name: "reviewer",
					description: "Code review",
					source: "bundled",
					filePath: "",
					futureField: 1,
				},
				{
					name: "custom",
					description: "My agent",
					source: "user",
					filePath: "C:\\agents\\custom.md",
					tools: ["read", "grep"],
					model: ["@slow"],
					spawns: [],
				},
			],
			disabled: ["scout"],
			warnings: ["broken: missing name"],
		});
		expect(result.agents[0]?.tools).toEqual([]);
		expect(result.agents[0]?.source).toBe("bundled");
		expect(result.agents[1]?.tools).toEqual(["read", "grep"]);
		expect(result.agents[1]?.model).toEqual(["@slow"]);
		expect(result.disabled).toEqual(["scout"]);
		expect(result.warnings).toEqual(["broken: missing name"]);
	});

	it("rejects a non-array agents field instead of rendering nothing", () => {
		expect(() => parseAgentsSnapshot({ agents: null, disabled: [] })).toThrow(/agents/);
	});

	it("rejects malformed entries at the boundary", () => {
		expect(() =>
			parseAgentsSnapshot({
				agents: [{ name: 1, description: "", source: "", filePath: "" }],
				disabled: [],
			}),
		).toThrow(/agents\[0\]/);
		expect(() =>
			parseAgentsSnapshot({
				agents: [{ name: "x", description: "", source: "", filePath: "", tools: [1] }],
				disabled: [],
			}),
		).toThrow(/agents\[0\]\.tools\[0\]/);
		expect(() => parseAgentsSnapshot({ agents: [], disabled: [1] })).toThrow(/disabled\[0\]/);
	});
});
