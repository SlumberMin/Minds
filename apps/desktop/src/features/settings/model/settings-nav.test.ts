import { describe, expect, it } from "vitest";
import type { SettingEntry } from "../../../bridge";
import { CURATED } from "./curated";
import {
	groupIdOf,
	readLastGroup,
	SETTINGS_GROUPS,
	searchGroups,
	settingsOf,
	writeLastGroup,
} from "./settings-nav";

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

function memory(): Pick<Storage, "getItem" | "setItem"> & { values: Map<string, string> } {
	const values = new Map<string, string>();
	return {
		values,
		getItem: (key) => values.get(key) ?? null,
		setItem: (key, value) => {
			values.set(key, value);
		},
	};
}

describe("settings navigation", () => {
	it("places every curated key in one of the eight groups", () => {
		for (const entry of CURATED) {
			expect(groupIdOf(entry.key), entry.key).not.toBeNull();
		}
	});

	it("prefers the most specific prefix", () => {
		// `model` also matches `modelRoles`; `providers.` must not be swallowed by it.
		expect(groupIdOf("providers.anthropic.slowMode")).toBe("models");
		expect(groupIdOf("modelRoles")).toBe("models");
		expect(groupIdOf("mystery.key")).toBeNull();
	});

	it("keeps the groups in the order people reach for them", () => {
		expect(SETTINGS_GROUPS.map((group) => group.id)).toEqual([
			"general",
			"appearance",
			"models",
			"extensions",
			"skills",
			"assistants",
			"permissions",
			"diagnostics",
		]);
	});

	it("splits entries by group without losing any", () => {
		const entries = [
			setting({ key: "tools.approvalMode" }),
			setting({ key: "bash.enabled" }),
			setting({ key: "mcp.enableProjectConfig" }),
			setting({ key: "update.auto" }),
		];
		expect(settingsOf(entries, "permissions").map((entry) => entry.key)).toEqual([
			"tools.approvalMode",
			"bash.enabled",
		]);
		expect(settingsOf(entries, "extensions")).toHaveLength(1);
		expect(settingsOf(entries, "general")).toHaveLength(1);
		expect(settingsOf(entries, "skills")).toHaveLength(0);
	});

	it("searches every group and says where each hit lives", () => {
		const entries = [
			setting({ key: "tools.approvalMode", description: "Approval behaviour" }),
			setting({ key: "update.auto", description: "Auto update" }),
			setting({ key: "mystery.key", description: "Approval of mysteries" }),
		];
		const hits = searchGroups(entries, "approval");
		expect(hits.map((hit) => hit.group?.id ?? null)).toEqual(["permissions", null]);
		expect(hits[0]?.entries).toHaveLength(1);
		expect(searchGroups(entries, "   ")).toEqual([]);
	});

	it("remembers the last group and falls back for an unknown one", () => {
		const storage = memory();
		expect(readLastGroup(storage)).toBe("general");
		writeLastGroup("permissions", storage);
		expect(readLastGroup(storage)).toBe("permissions");
		storage.setItem("minds.settings.group", "not-a-group");
		expect(readLastGroup(storage)).toBe("general");
	});
});

it("finds a familiar setting by its visible label as well as the engine key", () => {
	const list = [setting({ key: "compaction.thresholdPercent" })];
	expect(searchGroups(list, "何时整理")[0]?.entries).toEqual(list);
	expect(searchGroups(list, "thresholdPercent")[0]?.entries).toEqual(list);
});
