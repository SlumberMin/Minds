import { beforeEach, describe, expect, it, vi } from "vitest";
import { type PathRuleSet, PRESET_RULES, PRESET_VERSION } from "./path-rules";

const KEY = "minds.settings.pathRules";

/** The store reads storage once at import, so each case needs a fresh module. */
async function freshStore() {
	vi.resetModules();
	return (await import("./path-rules-store")).usePathRulesStore;
}

describe("path rules store", () => {
	beforeEach(() => {
		localStorage.clear();
	});

	it("starts from the shipped presets when nothing was saved", async () => {
		const store = await freshStore();
		const state = store.getState();
		expect(state.error).toBeNull();
		expect(state.set.presetVersion).toBe(PRESET_VERSION);
		expect(state.set.rules.map((rule) => rule.id)).toEqual(PRESET_RULES.map((rule) => rule.id));
	});

	it("keeps a changed decision across a reload", async () => {
		const first = await freshStore();
		first.getState().setDecision("file-preset-ssh", "read", "allow");
		expect(first.getState().set.customized).toBe(true);

		const second = await freshStore();
		const ssh = second.getState().set.rules.find((rule) => rule.id === "file-preset-ssh");
		expect(ssh?.read).toBe("allow");
		expect(second.getState().set.customized).toBe(true);
	});

	it("falls back to the presets and says so when the saved table cannot be read", async () => {
		localStorage.setItem(
			KEY,
			JSON.stringify({ presetVersion: 1, customized: false, rules: [{ id: "x" }] }),
		);
		const store = await freshStore();
		expect(store.getState().error).toMatch(/无法读取/);
		expect(store.getState().set.rules.length).toBe(PRESET_RULES.length);
	});

	it("takes newer presets when the saved table was never customized", async () => {
		const older: PathRuleSet = { presetVersion: 0, customized: false, rules: [] };
		localStorage.setItem(KEY, JSON.stringify(older));
		const store = await freshStore();
		expect(store.getState().set.presetVersion).toBe(PRESET_VERSION);
		expect(store.getState().set.rules.length).toBe(PRESET_RULES.length);
	});

	it("adds a custom rule in front, asking about everything", async () => {
		const store = await freshStore();
		store.getState().add("~/.docker/");
		const first = store.getState().set.rules[0];
		expect(first?.source).toBe("custom");
		expect(first?.isDirectory).toBe(true);
		expect(first?.read).toBe("ask");
		expect(first?.write).toBe("ask");
		expect(first?.delete).toBe("ask");
		// A custom rule does not make the presets the user's own.
		expect(store.getState().set.customized).toBe(false);
	});

	it("restores presets and keeps custom rules", async () => {
		const store = await freshStore();
		store.getState().remove("file-preset-ssh");
		store.getState().add("~/.docker/");
		store.getState().reset();
		const state = store.getState().set;
		expect(state.customized).toBe(false);
		expect(state.rules.length).toBe(PRESET_RULES.length + 1);
		expect(state.rules[0]?.source).toBe("custom");
	});

	it("has no match options without a shell to ask for the home directory", async () => {
		const store = await freshStore();
		await store.getState().ensureLoaded();
		expect(store.getState().matchOptions).toBeNull();
	});
});
