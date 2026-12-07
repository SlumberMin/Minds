import { describe, expect, it } from "vitest";
import { classify, diffStats, parseDiff } from "./diff-model";

describe("diff model", () => {
	it("classifies the line kinds git emits", () => {
		expect(classify("diff --git a/x b/x")).toBe("meta");
		expect(classify("--- a/x")).toBe("meta");
		expect(classify("+++ b/x")).toBe("meta");
		expect(classify("@@ -1,2 +1,3 @@")).toBe("hunk");
		expect(classify("+added")).toBe("added");
		expect(classify("-removed")).toBe("removed");
		expect(classify(" context")).toBe("context");
	});

	it("numbers added and removed lines from the hunk header", () => {
		const text = ["@@ -1,2 +1,3 @@", " one", "+two", " three", "-four"].join("\n");
		const lines = parseDiff(text);
		const added = lines.find((line) => line.kind === "added");
		const removed = lines.find((line) => line.kind === "removed");
		// `one` is line 1 on both sides, `+two` adds a line to the new file, and
		// `three` therefore sits at old 2 / new 3 — so `-four` is the old file's
		// line 3. Both counters advance only on the side a line belongs to.
		expect(added?.newLine).toBe(2);
		expect(added?.oldLine).toBeNull();
		expect(removed?.oldLine).toBe(3);
		expect(removed?.newLine).toBeNull();
	});

	it("advances only the new side for an added line", () => {
		const lines = parseDiff("@@ -1,1 +1,2 @@\n context\n+new");
		const context = lines.find((line) => line.kind === "context");
		const added = lines.find((line) => line.kind === "added");
		expect(context).toMatchObject({ oldLine: 1, newLine: 1 });
		expect(added).toMatchObject({ oldLine: null, newLine: 2 });
	});

	// A diff that claims no changes must count as zero, not as one per line.
	it("counts only real additions and removals", () => {
		const lines = parseDiff("@@ -1,1 +1,1 @@\n same");
		expect(diffStats(lines)).toEqual({ added: 0, removed: 0 });
	});

	it("survives a hunk header with counts omitted", () => {
		const lines = parseDiff("@@ -5 +5 @@\n-old\n+new");
		expect(lines[1]).toMatchObject({ kind: "removed", oldLine: 5 });
		expect(lines[2]).toMatchObject({ kind: "added", newLine: 5 });
	});

	it("ignores an empty diff", () => {
		expect(parseDiff("")).toEqual([]);
		expect(diffStats([])).toEqual({ added: 0, removed: 0 });
	});

	it("keeps only the first character of the prefix out of the text", () => {
		const lines = parseDiff("@@ -1,1 +1,1 @@\n+++plus");
		// `+++plus` is an added line whose content begins with `++`.
		expect(lines[1]?.text).toBe("++plus");
	});
});
