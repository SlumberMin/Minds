import { describe, expect, it } from "vitest";
import type { ModelEntry, SettingEntry } from "../../../bridge";
import {
	displayValue,
	editorFor,
	filterSettings,
	formatTokens,
	groupOf,
	groupSettings,
	modelsByProvider,
	OTHER_GROUP,
} from "./settings-model";

function setting(overrides: Partial<SettingEntry> = {}): SettingEntry {
	return {
		key: "tools.approvalMode",
		kind: "enum",
		value: "yolo",
		description: "",
		choices: ["yolo", "write"],
		source: null,
		...overrides,
	};
}

function model(overrides: Partial<ModelEntry> = {}): ModelEntry {
	return {
		provider: "acme",
		kind: "chat",
		id: "fast",
		selector: "acme/fast",
		name: "fast",
		contextWindow: 1_000_000,
		maxTokens: 384_000,
		reasoning: true,
		thinking: ["high"],
		input: ["text"],
		pricingStatus: "fixed",
		...overrides,
	};
}

describe("settings model", () => {
	it("assigns a key to its group by prefix", () => {
		expect(groupOf("tools.approvalMode")).toBe("工具与审批");
		expect(groupOf("theme.light")).toBe("外观");
		expect(groupOf("modelRoles")).toBe("模型");
		expect(groupOf("mystery.key")).toBe(OTHER_GROUP);
	});

	// "model" is a prefix of "modelRoles" but so is "models."; the longest match
	// wins so a future `models.x` does not land in the model group.
	it("prefers the most specific prefix", () => {
		expect(groupOf("providers.anthropic.slowMode")).toBe("Provider");
	});

	it("renders values as a glance", () => {
		expect(displayValue(setting({ value: true, kind: "boolean" }))).toBe("开");
		expect(displayValue(setting({ value: false, kind: "boolean" }))).toBe("关");
		expect(displayValue(setting({ value: null }))).toBe("未设置");
		expect(displayValue(setting({ value: "yolo" }))).toBe("yolo");
		expect(displayValue(setting({ value: [] }))).toBe("空");
		expect(displayValue(setting({ value: ["a", "b"] }))).toBe("2 项");
		expect(displayValue(setting({ value: { a: 1 } }))).toBe("1 个键");
	});

	// Arrays and records need add/remove; a text box would be a way to corrupt
	// them, so no editor is offered at all.
	it("offers no editor for a collection", () => {
		expect(editorFor(setting({ kind: "array" }))).toBeNull();
		expect(editorFor(setting({ kind: "record" }))).toBeNull();
	});

	it("offers the control matching the type", () => {
		expect(editorFor(setting({ kind: "boolean" }))).toBe("boolean");
		expect(editorFor(setting({ kind: "number" }))).toBe("number");
		expect(editorFor(setting({ kind: "string" }))).toBe("text");
		expect(editorFor(setting({ kind: "enum" }))).toBe("enum");
	});

	// An enum whose options could not be recovered falls back to text rather
	// than inventing a dropdown.
	it("falls back to text for an enum with unknown options", () => {
		expect(editorFor(setting({ kind: "enum", choices: null }))).toBe("text");
	});

	it("searches keys and descriptions case-insensitively", () => {
		const entries = [
			setting({ key: "theme.light", description: "Light theme name" }),
			setting({ key: "tools.approvalMode", description: "Approval behaviour" }),
		];
		expect(filterSettings(entries, "THEME").map((entry) => entry.key)).toEqual(["theme.light"]);
		expect(filterSettings(entries, "behaviour").map((entry) => entry.key)).toEqual([
			"tools.approvalMode",
		]);
		expect(filterSettings(entries, "  ")).toHaveLength(2);
	});

	it("groups entries in the declared order and drops empty groups", () => {
		const grouped = groupSettings([
			setting({ key: "theme.light" }),
			setting({ key: "tools.approvalMode" }),
			setting({ key: "aaa.unknown" }),
		]);
		expect(grouped.map((group) => group.label)).toEqual(["工具与审批", "外观", OTHER_GROUP]);
	});

	it("abbreviates context sizes", () => {
		expect(formatTokens(1_000_000)).toBe("1.0M");
		expect(formatTokens(384_000)).toBe("384k");
		expect(formatTokens(512)).toBe("512");
		expect(formatTokens(null)).toBe("—");
	});

	it("groups models by provider", () => {
		const grouped = modelsByProvider([
			model({ provider: "a", id: "1" }),
			model({ provider: "a", id: "2" }),
			model({ provider: "b", id: "3" }),
		]);
		expect(grouped.map((group) => [group.provider, group.models.length])).toEqual([
			["a", 2],
			["b", 1],
		]);
	});
});
