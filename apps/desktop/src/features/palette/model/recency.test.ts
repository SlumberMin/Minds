import { describe, expect, it } from "vitest";
import { recentCommandIds, recordCommandUse } from "./recency";

/** A storage that keeps its values for the duration of one test. */
function memoryStorage(): Pick<Storage, "getItem" | "setItem"> {
	const values = new Map<string, string>();
	return {
		getItem: (key) => values.get(key) ?? null,
		setItem: (key, value) => {
			values.set(key, value);
		},
	};
}

describe("recentCommandIds", () => {
	it("has nothing to show before the first run", () => {
		expect(recentCommandIds(memoryStorage())).toEqual([]);
	});

	it("returns nothing for a value it cannot read", () => {
		const broken = {
			getItem: () => "{not json",
			setItem: () => undefined,
		};
		expect(recentCommandIds(broken)).toEqual([]);
	});

	it("keeps only strings", () => {
		const storage = memoryStorage();
		storage.setItem("minds.palette.recent", JSON.stringify(["a", 3, null, "b"]));
		expect(recentCommandIds(storage)).toEqual(["a", "b"]);
	});
});

describe("recordCommandUse", () => {
	it("puts the newest command first", () => {
		const storage = memoryStorage();
		recordCommandUse("a", storage);
		recordCommandUse("b", storage);
		expect(recentCommandIds(storage)).toEqual(["b", "a"]);
	});

	it("does not list the same command twice", () => {
		const storage = memoryStorage();
		recordCommandUse("a", storage);
		recordCommandUse("b", storage);
		recordCommandUse("a", storage);
		expect(recentCommandIds(storage)).toEqual(["a", "b"]);
	});

	it("stops remembering before the list stops being a shortcut", () => {
		const storage = memoryStorage();
		for (let index = 0; index < 12; index += 1) recordCommandUse(`command.${index}`, storage);
		expect(recentCommandIds(storage)).toHaveLength(8);
		expect(recentCommandIds(storage)[0]).toBe("command.11");
	});

	it("survives a storage that refuses to write", () => {
		const blocked = {
			getItem: () => null,
			setItem: () => {
				throw new Error("blocked");
			},
		};
		expect(() => recordCommandUse("a", blocked)).not.toThrow();
	});
});
