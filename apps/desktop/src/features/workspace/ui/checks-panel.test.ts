import { describe, expect, it } from "vitest";
import { changeSetVersion } from "./checks-panel";

const change = (path: string, worktree = "M") => ({
	path,
	index: ".",
	worktree,
	staged: false,
	untracked: false,
	outsideWorkspace: false,
	originalPath: null,
});

describe("check result version", () => {
	it("is stable across ordering and changes when files change", () => {
		const a = changeSetVersion([change("a.ts"), change("b.ts")]);
		expect(changeSetVersion([change("b.ts"), change("a.ts")])).toBe(a);
		expect(changeSetVersion([change("a.ts")])).not.toBe(a);
		expect(changeSetVersion(null)).toBe("unknown");
	});
});
