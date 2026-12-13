import { describe, expect, it } from "vitest";
import {
	canSave,
	failed,
	initialSaveState,
	isDirty,
	type SaveState,
	saved,
	saveLabel,
} from "./save-model";

const loaded: SaveState = { draft: "a", saved: "a", phase: "idle", error: null };

describe("save model", () => {
	it("a freshly loaded file is not dirty", () => {
		expect(isDirty(loaded)).toBe(false);
		expect(canSave(loaded)).toBe(false);
	});

	it("editing makes it dirty and saveable", () => {
		const edited = { ...loaded, draft: "b" };
		expect(isDirty(edited)).toBe(true);
		expect(canSave(edited)).toBe(true);
	});

	it("reverting the edit clears the dirty flag", () => {
		const reverted = { ...loaded, draft: "a", saved: "a" };
		expect(isDirty(reverted)).toBe(false);
	});

	it("a successful save moves the baseline", () => {
		const result = saved({ ...loaded, draft: "b" });
		expect(isDirty(result)).toBe(false);
		expect(result.phase).toBe("saved");
		expect(saveLabel(result)).toBe("已保存");
	});

	it("keeps a newer draft even if it is empty when the previous write completes", () => {
		const result = saved({ ...loaded, draft: "", phase: "saving" }, "b");
		expect(result.draft).toBe("");
		expect(result.saved).toBe("b");
		expect(saveLabel(result)).toBeNull();
		expect(canSave(result)).toBe(true);
	});

	// The bug this guards: a failed save must not look like a success.
	it("a failed save keeps the draft and the dirty flag", () => {
		const result = failed({ ...loaded, draft: "b" }, "disk full");
		expect(isDirty(result)).toBe(true);
		expect(canSave(result)).toBe(true);
		expect(result.error).toBe("disk full");
		expect(saveLabel(result)).toBeNull();
	});

	it("no status is shown for an unedited file", () => {
		expect(saveLabel(loaded)).toBeNull();
	});

	it("a save in flight says so and blocks a second one", () => {
		const saving: SaveState = { ...loaded, draft: "b", phase: "saving" };
		expect(saveLabel(saving)).toBe("正在保存…");
		expect(canSave(saving)).toBe(false);
	});

	it("the initial state is empty and clean", () => {
		expect(isDirty(initialSaveState)).toBe(false);
	});
});
