import { describe, expect, it } from "vitest";
import { parseSkillsSnapshot } from "./skills";

describe("parseSkillsSnapshot", () => {
	it("accepts the shape OMP actually emits", () => {
		const result = parseSkillsSnapshot({
			skills: [
				{
					name: "pdf",
					description: "Work with PDFs",
					filePath: "C:\\skills\\pdf\\SKILL.md",
					baseDir: "C:\\skills\\pdf",
					source: "user",
					hide: false,
					futureField: 1,
				},
			],
			ignored: ["pdf"],
			warnings: ["broken: missing frontmatter"],
		});
		expect(result.skills[0]?.name).toBe("pdf");
		expect(result.skills[0]?.filePath).toContain("SKILL.md");
		expect(result.ignored).toEqual(["pdf"]);
		expect(result.warnings).toEqual(["broken: missing frontmatter"]);
	});

	it("rejects a non-array skills field instead of rendering nothing", () => {
		expect(() => parseSkillsSnapshot({ skills: null, ignored: [] })).toThrow(/skills/);
	});

	it("rejects malformed entries at the boundary", () => {
		expect(() =>
			parseSkillsSnapshot({
				skills: [{ name: 1, description: "", filePath: "", baseDir: "", source: "", hide: false }],
				ignored: [],
			}),
		).toThrow(/skills\[0\]/);
		expect(() => parseSkillsSnapshot({ skills: [], ignored: [1] })).toThrow(/ignored\[0\]/);
	});

	it("treats absent warnings as empty", () => {
		expect(parseSkillsSnapshot({ skills: [], ignored: [] }).warnings).toEqual([]);
	});
});
