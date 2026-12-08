import { beforeEach, describe, expect, it } from "vitest";
import { useHooksStore } from "./hooks-store";

const KEY = "minds.settings.hooks";

const spec = {
	id: "h1",
	event: "permission-request" as const,
	command: "node hook.cjs",
	timeoutS: 10,
};

describe("hooks store", () => {
	beforeEach(() => {
		localStorage.clear();
		useHooksStore.setState({ hooks: [], error: null, loaded: false });
	});

	it("starts with no hooks", () => {
		useHooksStore.getState().ensureLoaded();
		expect(useHooksStore.getState().hooks).toEqual([]);
		expect(useHooksStore.getState().error).toBeNull();
	});

	it("adds, persists and reloads a validated spec", () => {
		useHooksStore.getState().ensureLoaded();
		useHooksStore.getState().addHook(spec);
		expect(useHooksStore.getState().hooks).toEqual([spec]);
		expect(JSON.parse(localStorage.getItem(KEY) ?? "[]")).toEqual([spec]);

		useHooksStore.setState({ hooks: [], loaded: false });
		useHooksStore.getState().ensureLoaded();
		expect(useHooksStore.getState().hooks).toEqual([spec]);
	});

	it("discards the whole table when one entry is unreadable", () => {
		localStorage.setItem(
			KEY,
			JSON.stringify([spec, { id: "bad", event: "not-an-event", command: "x", timeoutS: 1 }]),
		);
		useHooksStore.getState().ensureLoaded();
		expect(useHooksStore.getState().hooks).toEqual([]);
		expect(useHooksStore.getState().error).toContain("无法读取");
	});

	it("removes by id and persists the remainder", () => {
		useHooksStore.setState({ hooks: [spec, { ...spec, id: "h2" }] });
		useHooksStore.getState().removeHook("h1");
		expect(useHooksStore.getState().hooks.map((hook) => hook.id)).toEqual(["h2"]);
		expect(JSON.parse(localStorage.getItem(KEY) ?? "[]")).toHaveLength(1);
	});
});
