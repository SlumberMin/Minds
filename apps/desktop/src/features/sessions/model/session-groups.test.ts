import { describe, expect, it } from "vitest";
import type { SessionSummaryDto } from "../../../bridge";
import { filterSessionGroups, groupSessions, sessionPathKey } from "./session-groups";

function session(id: string, cwd: string): SessionSummaryDto {
	return {
		id,
		title: id,
		timestamp: "2026-12-08T10:00:00Z",
		cwd,
		entryCount: 3,
		malformedLines: 0,
		degraded: false,
	};
}

describe("workspace groups", () => {
	it("keeps index order and the original paths, separating same-name folders", () => {
		const first = session("first", "D:\\Work\\Demo\\");
		const last = session("last", "d:/work/demo");
		const groups = groupSessions([first, session("other", "C:/Work/Demo"), last]);
		expect(groups.map((group) => group.path)).toEqual([first.cwd, "C:/Work/Demo"]);
		expect(groups.map((group) => group.pathHint)).toEqual([first.cwd, "C:/Work/Demo"]);
		expect(groups[0]?.sessions).toEqual([first, last]);
		expect(groups[0]?.key).toBe(groupSessions([last])[0]?.key);
		expect(groupSessions([])).toEqual([]);
	});

	it("shows the differing parent even with a long common prefix", () => {
		const groups = groupSessions([
			session("a", "/home/projects/long-parent/one/demo"),
			session("b", "/home/projects/long-parent/two/demo"),
		]);
		expect(groups.map((group) => group.pathHint)).toEqual(["…/one/demo", "…/two/demo"]);
	});

	it("folds Windows extended and network paths but respects POSIX case and roots", () => {
		expect(sessionPathKey("\\\\?\\C:\\Work\\Demo")).toBe(sessionPathKey("c:/work/demo/"));
		expect(sessionPathKey("\\\\?\\UNC\\NAS\\Share")).toBe(sessionPathKey("//nas/share/"));
		expect(sessionPathKey("\\\\NAS\\Share")).toBe(sessionPathKey("//nas/Share"));
		expect(sessionPathKey("/Home/A/")).not.toBe(sessionPathKey("/home/A"));
		expect(sessionPathKey("/home//a/")).toBe("/home/a");
		expect(sessionPathKey("/")).toBe("/");
	});

	it("uses the registered identity for subdirectories and never infers one from a name", () => {
		const workspace = { id: "one", name: "Demo" };
		const groups = groupSessions(
			[
				session("one", "/work/Demo"),
				session("two", "/copy/Demo"),
				session("child", "/work/Demo/src"),
				session("outside", "/archive/Demo"),
			],
			new Map([
				["/work/Demo", workspace],
				["/work/Demo/src", workspace],
				["/copy/Demo", { id: "two", name: "Demo" }],
			]),
		);
		expect(groups.map((group) => group.sessions.map((row) => row.id))).toEqual([
			["one", "child"],
			["two"],
			["outside"],
		]);
		expect(groups.every((group) => group.pathHint)).toBe(true);
	});

	it("keeps blank historical directories separate even from a real folder with that label", () => {
		const groups = groupSessions([
			session("old", ""),
			session("real", "/未关联工作区"),
			session("blank", "  "),
		]);
		expect(groups).toHaveLength(2);
		expect(groups[0]).toMatchObject({ label: "未关联工作区", path: "" });
		expect(groups[0]?.sessions.map((row) => row.id)).toEqual(["old", "blank"]);
	});

	it("filters by title, name and full path without losing same-name context", () => {
		const groups = groupSessions([session("ReadMe", "D:\\Work\\Demo"), session("笔记", "C:/Demo")]);
		expect(filterSessionGroups(groups, "  DEMO ", new Map())).toEqual(groups);
		expect(filterSessionGroups(groups, "readme", new Map())).toEqual([groups[0]]);
		expect(filterSessionGroups(groups, "d:/work", new Map())).toEqual([groups[0]]);
		expect(filterSessionGroups(groups, "C:\\Demo\\", new Map())).toEqual([groups[1]]);
		expect(filterSessionGroups(groups, "笔记", new Map())).toEqual([groups[1]]);
		expect(filterSessionGroups(groups, "未知", new Map())).toEqual([]);
	});
});
