import { describe, expect, it } from "vitest";
import type { DirEntryDto } from "../../../bridge";
import { entrySizeLabel, fileKindHint, initialTreeState, visibleRows } from "./tree-store";

function entry(path: string, kind: DirEntryDto["kind"] = "file"): DirEntryDto {
	return { name: path.split("/").at(-1) ?? path, path, kind, size: kind === "file" ? 100 : null };
}

describe("visibleRows", () => {
	it("returns nothing before the root is loaded", () => {
		expect(visibleRows(initialTreeState)).toEqual([]);
	});

	it("shows the root entries collapsed", () => {
		const state = {
			...initialTreeState,
			listings: { "": [entry("src", "directory"), entry("README.md")] },
		};
		const rows = visibleRows(state);
		expect(rows.map((row) => row.entry.path)).toEqual(["src", "README.md"]);
		expect(rows.map((row) => row.depth)).toEqual([0, 0]);
	});

	it("descends into expanded directories with increasing depth", () => {
		const state = {
			...initialTreeState,
			listings: {
				"": [entry("src", "directory")],
				src: [entry("src/main.rs"), entry("src/lib.rs")],
			},
			expanded: new Set(["src"]),
		};
		const rows = visibleRows(state);
		expect(rows.map((row) => row.entry.path)).toEqual(["src", "src/main.rs", "src/lib.rs"]);
		expect(rows.map((row) => row.depth)).toEqual([0, 1, 1]);
	});

	it("does not descend into a loaded but collapsed directory", () => {
		const state = {
			...initialTreeState,
			listings: { "": [entry("src", "directory")], src: [entry("src/main.rs")] },
			expanded: new Set<string>(),
		};
		expect(visibleRows(state).map((row) => row.entry.path)).toEqual(["src"]);
	});

	it("handles two levels of nesting", () => {
		const state = {
			...initialTreeState,
			listings: {
				"": [entry("a", "directory")],
				a: [entry("a/b", "directory")],
				"a/b": [entry("a/b/c.rs")],
			},
			expanded: new Set(["a", "a/b"]),
		};
		const rows = visibleRows(state);
		expect(rows.map((row) => [row.entry.path, row.depth])).toEqual([
			["a", 0],
			["a/b", 1],
			["a/b/c.rs", 2],
		]);
	});
});

describe("entrySizeLabel", () => {
	it("formats bytes, kilobytes and megabytes", () => {
		expect(entrySizeLabel({ ...entry("a"), size: 512 })).toBe("512 B");
		expect(entrySizeLabel({ ...entry("a"), size: 2048 })).toBe("2.0 kB");
		expect(entrySizeLabel({ ...entry("a"), size: 3 * 1024 * 1024 })).toBe("3.0 MB");
	});

	it("has no label for a directory", () => {
		expect(entrySizeLabel(entry("src", "directory"))).toBeNull();
	});
});

describe("fileKindHint", () => {
	it("recognises code, text and config", () => {
		expect(fileKindHint("main.rs")).toBe("code");
		expect(fileKindHint("app.tsx")).toBe("code");
		expect(fileKindHint("NOTES.md")).toBe("text");
		expect(fileKindHint("Cargo.toml")).toBe("config");
	});

	it("does not treat a dotfile as having an extension", () => {
		expect(fileKindHint(".gitignore")).toBe("other");
	});

	it("falls back to other", () => {
		expect(fileKindHint("blob.bin")).toBe("other");
	});
});
