import { describe, expect, it } from "vitest";
import type { TimelineItem } from "./timeline";
import type { ToolCallEntry } from "./tool-call-state";
import { turnChangedFiles } from "./turn-changes";

function call(
	id: string,
	tool: string,
	path: string,
	extra: Partial<ToolCallEntry> = {},
): TimelineItem {
	return {
		kind: "tool",
		call: {
			id,
			tool,
			input: { path },
			phase: "finished",
			error: null,
			exitCode: null,
			output: "",
			...extra,
		} as ToolCallEntry,
	};
}

describe("turn changed files", () => {
	it("lists successful writes once, ignores reads and failures", () => {
		const items = [
			call("1", "read", "a.ts"),
			call("2", "write", "b.ts"),
			call("3", "edit", "b.ts"),
			call("4", "edit", "c.ts", { error: "denied" }),
			call("5", "Edit", "d.ts"),
		];
		expect(turnChangedFiles(items)).toEqual(["b.ts", "d.ts"]);
	});
});

import { outsideScope } from "./turn-changes";

describe("task scope", () => {
	it("flags absolute paths outside the task directory only", () => {
		expect(outsideScope("src/a.ts", "D:/repo")).toBe(false);
		expect(outsideScope("D:/repo/src/a.ts", "D:/repo")).toBe(false);
		expect(outsideScope("d:/Repo/b.ts", "D:/repo/")).toBe(false);
		expect(outsideScope("D:/repo-other/a.ts", "D:/repo")).toBe(true);
		expect(outsideScope("/etc/hosts", "/home/me/repo")).toBe(true);
		expect(outsideScope("/etc/hosts", null)).toBe(false);
	});
});
