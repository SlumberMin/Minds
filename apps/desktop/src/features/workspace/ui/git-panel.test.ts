import { describe, expect, it } from "vitest";
import type { GitFileChange, RepositoryState } from "../../../bridge";
import { branchSummary, changeLabel, groupChanges } from "./git-panel";

function change(overrides: Partial<GitFileChange> = {}): GitFileChange {
	return {
		path: "src/main.ts",
		index: ".",
		worktree: "M",
		staged: false,
		untracked: false,
		outsideWorkspace: false,
		originalPath: null,
		...overrides,
	};
}

function repository(overrides: Partial<RepositoryState> = {}): RepositoryState {
	return {
		branch: "main",
		detached: false,
		unborn: false,
		head: "abc",
		upstream: null,
		ahead: 0,
		behind: 0,
		stashCount: 0,
		changes: [],
		...overrides,
	};
}

describe("git panel model", () => {
	it("names an untracked file before anything else", () => {
		expect(changeLabel(change({ untracked: true, index: "?", worktree: "?" }))).toBe("未跟踪");
	});

	it("distinguishes a fully staged change from one with more edits", () => {
		expect(changeLabel(change({ index: "M", worktree: ".", staged: true }))).toBe("已暂存");
		expect(changeLabel(change({ index: "M", worktree: "M", staged: true }))).toBe(
			"已暂存 · 有改动",
		);
	});

	it("splits staged from unstaged", () => {
		const changes = [
			change({ path: "a", index: "M", worktree: ".", staged: true }),
			change({ path: "b" }),
		];
		const { staged, unstaged } = groupChanges(changes);
		expect(staged.map((entry) => entry.path)).toEqual(["a"]);
		expect(unstaged.map((entry) => entry.path)).toEqual(["b"]);
	});

	// A file staged outside the opened folder is still in the index, so the
	// commit button's count must include it to match what git actually commits.
	it("counts a staged file outside the workspace toward the commit", () => {
		const changes = [
			change({ path: "module/part.txt", index: "M", worktree: ".", staged: true }),
			change({
				path: "outside.txt",
				index: "M",
				worktree: ".",
				staged: true,
				outsideWorkspace: true,
			}),
		];
		const { staged } = groupChanges(changes);
		expect(staged.map((entry) => entry.path)).toEqual(["module/part.txt", "outside.txt"]);
	});

	// Every file lands in exactly one group; a file shown twice is worse than
	// one shown in the wrong group.
	it("puts each file in exactly one group", () => {
		const changes = [
			change({ path: "a", index: "M", worktree: ".", staged: true }),
			change({ path: "b" }),
			change({ path: "c", untracked: true, index: "?", worktree: "?" }),
		];
		const { staged, unstaged } = groupChanges(changes);
		expect(staged.length + unstaged.length).toBe(changes.length);
	});

	it("summarises branch with ahead and behind", () => {
		expect(branchSummary(repository())).toBe("main");
		expect(branchSummary(repository({ ahead: 3, behind: 1 }))).toBe("main · ↑3 ↓1");
	});

	it("says so when HEAD is detached", () => {
		expect(branchSummary(repository({ branch: null, detached: true }))).toBe("游离 HEAD");
	});
});
