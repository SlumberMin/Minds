import { describe, expect, it } from "vitest";
import type { PathRule, PathRuleSet } from "../../../bridge";
import { addCustomRule, moveRule, removeRule, updateRule } from "./path-rules";

function preset(id: string): PathRule {
	return {
		id: `file-preset-${id}`,
		source: "preset",
		path: `~/.${id}/`,
		isDirectory: true,
		read: "ask",
		write: "ask",
		delete: "deny",
	};
}

function table(): PathRuleSet {
	return { presetVersion: 1, customized: false, rules: [preset("ssh"), preset("aws")] };
}

describe("path rule editing", () => {
	it("puts a custom rule in front, asking about everything", () => {
		const set = addCustomRule(
			table(),
			{ path: "~/.docker/", isDirectory: true, read: "ask", write: "ask", delete: "ask" },
			"1",
		);
		expect(set.rules[0]?.id).toBe("file-custom-1");
		expect(set.rules[0]?.source).toBe("custom");
		// A custom rule does not make the presets the user's own.
		expect(set.customized).toBe(false);
	});

	it("marks the set customized once a preset is edited, removed or reordered", () => {
		expect(updateRule(table(), "file-preset-ssh", { read: "allow" }).customized).toBe(true);
		expect(removeRule(table(), "file-preset-ssh").customized).toBe(true);
		expect(moveRule(table(), "file-preset-ssh", 1).customized).toBe(true);
	});

	it("leaves an untouched preset table un-customized", () => {
		const set = addCustomRule(
			table(),
			{ path: "~/x", isDirectory: false, read: "allow", write: "allow", delete: "deny" },
			"1",
		);
		expect(updateRule(set, "file-custom-1", { write: "ask" }).customized).toBe(false);
		expect(removeRule(set, "file-custom-1").customized).toBe(false);
	});

	it("moves a rule one row and refuses to move it off either end", () => {
		const base = table();
		const moved = moveRule(base, "file-preset-ssh", 1);
		expect(moved.rules.map((rule) => rule.id)).toEqual(["file-preset-aws", "file-preset-ssh"]);
		expect(moveRule(base, "file-preset-ssh", -1)).toBe(base);
		expect(moveRule(base, "file-preset-aws", 1)).toBe(base);
		expect(moveRule(base, "file-preset-missing", 1)).toBe(base);
	});

	it("keeps the other rows when one is removed", () => {
		const set = removeRule(table(), "file-preset-ssh");
		expect(set.rules.map((rule) => rule.id)).toEqual(["file-preset-aws"]);
	});
});
