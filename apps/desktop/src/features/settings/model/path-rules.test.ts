import { describe, expect, it } from "vitest";
import {
	addCustomRule,
	defaultRuleSet,
	effectiveDecision,
	evaluate,
	moveRule,
	normalizePath,
	type PathRule,
	PRESET_RULES,
	removeRule,
	resetPresets,
	updateRule,
	upgradePresets,
} from "./path-rules";

const POSIX = { home: "/home/u" };
const WIN = { home: "C:\\Users\\U", caseInsensitive: true };

const firstPreset = PRESET_RULES[0];
if (!firstPreset) throw new Error("预置规则不能为空");

describe("path rules", () => {
	it("normalizes ~, separators and trailing slashes", () => {
		expect(normalizePath("~/.ssh/", POSIX)).toBe("/home/u/.ssh");
		expect(normalizePath("~\\.ssh\\config", WIN)).toBe("c:/users/u/.ssh/config");
		expect(normalizePath("C:/", WIN)).toBe("c:/");
	});

	// WorkBuddy's headline example: reading ssh config is fine, changing it is not.
	it("splits read / write / delete for the same file", () => {
		const set = defaultRuleSet();
		expect(evaluate(set, "/home/u/.ssh/config", "read", POSIX).decision).toBe("allow");
		expect(evaluate(set, "/home/u/.ssh/config", "write", POSIX).decision).toBe("ask");
	});

	it("first match wins: the file rule beats the stricter directory rule", () => {
		const set = defaultRuleSet();
		expect(evaluate(set, "/home/u/.ssh/id_ed25519.pub", "read", POSIX).decision).toBe("allow");
		const priv = evaluate(set, "/home/u/.ssh/id_ed25519", "read", POSIX);
		expect(priv.decision).toBe("ask");
		expect(priv.rule?.id).toBe("file-preset-ssh");
	});

	it("directory rules cover descendants but not siblings with a shared prefix", () => {
		const set = defaultRuleSet();
		expect(evaluate(set, "/home/u/.ssh/keys/a", "delete", POSIX).decision).toBe("deny");
		expect(evaluate(set, "/home/u/.sshx/a", "delete", POSIX).rule).toBeNull();
	});

	it("matches case-insensitively on Windows", () => {
		const set = defaultRuleSet();
		expect(evaluate(set, "c:\\users\\u\\.SSH\\Config", "read", WIN).rule?.id).toBe(
			"file-preset-ssh-config",
		);
	});

	it("falls back to read allow / write ask / delete ask", () => {
		const set = defaultRuleSet();
		const p = "/home/u/project/a.ts";
		expect(evaluate(set, p, "read", POSIX)).toEqual({ decision: "allow", rule: null });
		expect(evaluate(set, p, "write", POSIX).decision).toBe("ask");
		expect(evaluate(set, p, "delete", POSIX).decision).toBe("ask");
	});

	it("custom rules go first and override presets", () => {
		const set = addCustomRule(
			defaultRuleSet(),
			{ path: "~/.ssh/", isDirectory: true, read: "allow", write: "allow", delete: "allow" },
			"1",
		);
		expect(set.rules[0]?.source).toBe("custom");
		expect(evaluate(set, "/home/u/.ssh/id_rsa", "delete", POSIX).decision).toBe("allow");
		expect(set.customized).toBe(false);
	});

	it("marks the set customized when a preset is edited, removed or reordered", () => {
		const base = defaultRuleSet();
		expect(updateRule(base, "file-preset-ssh", { read: "allow" }).customized).toBe(true);
		expect(removeRule(base, "file-preset-ssh").customized).toBe(true);
		expect(moveRule(base, "file-preset-ssh", 1).customized).toBe(true);
		expect(moveRule(base, firstPreset.id, -1)).toBe(base);
	});

	it("upgrades presets only while the user has not customized them", () => {
		const extra: PathRule = { ...firstPreset, id: "file-preset-new", path: "~/.docker/" };
		const withCustom = addCustomRule(
			defaultRuleSet(),
			{ path: "~/x", isDirectory: false, read: "allow", write: "allow", delete: "deny" },
			"1",
		);
		const up = upgradePresets(withCustom, [extra], 99);
		expect(up.presetVersion).toBe(99);
		expect(up.rules.map((r) => r.id)).toEqual(["file-custom-1", "file-preset-new"]);

		const edited = updateRule(withCustom, "file-preset-ssh", { read: "allow" });
		const kept = upgradePresets(edited, [extra], 99);
		expect(kept.rules).toBe(edited.rules);
		expect(kept.presetVersion).toBe(99);
		expect(upgradePresets(up, [extra], 99)).toBe(up);
	});

	it("reset restores presets and keeps custom rules", () => {
		const set = removeRule(
			addCustomRule(
				defaultRuleSet(),
				{ path: "~/x", isDirectory: false, read: "allow", write: "allow", delete: "allow" },
				"1",
			),
			"file-preset-ssh",
		);
		const reset = resetPresets(set);
		expect(reset.customized).toBe(false);
		expect(reset.rules.length).toBe(PRESET_RULES.length + 1);
		expect(reset.rules[0]?.id).toBe("file-custom-1");
	});

	it("combines with the approval mode without ever loosening deny", () => {
		expect(effectiveDecision("yolo", "delete", "deny")).toBe("deny");
		expect(effectiveDecision("yolo", "write", "ask")).toBe("allow");
		expect(effectiveDecision("read-only", "write", "allow")).toBe("deny");
		expect(effectiveDecision("read-only", "read", "ask")).toBe("ask");
		expect(effectiveDecision("ask-before-write", "write", "allow")).toBe("allow");
	});
});
