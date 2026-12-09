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
