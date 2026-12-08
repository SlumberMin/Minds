import { describe, expect, it } from "vitest";
import type { SessionSummaryDto } from "../../../bridge";
import { bucketOf, groupSessions } from "./session-groups";

const NOW = new Date(2026, 11, 8, 15, 30);

function session(id: string, timestamp: string): SessionSummaryDto {
	return {
		id,
		title: id,
		timestamp,
		cwd: "C:/work/minds",
		entryCount: 3,
		malformedLines: 0,
		degraded: false,
	};
}

describe("bucketOf", () => {
	it("puts the same calendar day in today, whatever the clock time", () => {
		expect(bucketOf(new Date(2026, 11, 8, 0, 5).toISOString(), NOW)).toBe("today");
		expect(bucketOf(new Date(2026, 11, 8, 23, 55).toISOString(), NOW)).toBe("today");
	});

	it("puts the previous calendar day in yesterday", () => {
		expect(bucketOf(new Date(2026, 11, 7, 23, 59).toISOString(), NOW)).toBe("yesterday");
	});

	it("puts anything older in earlier", () => {
		expect(bucketOf(new Date(2026, 11, 6, 10, 0).toISOString(), NOW)).toBe("earlier");
	});

	it("treats an unparseable timestamp as the oldest bucket", () => {
		expect(bucketOf("not a date", NOW)).toBe("earlier");
	});

	it("treats a clock ahead of the reader as today rather than a negative age", () => {
		expect(bucketOf(new Date(2026, 11, 9, 1, 0).toISOString(), NOW)).toBe("today");
	});
});

describe("groupSessions", () => {
	it("returns buckets in reading order and drops the empty ones", () => {
		const groups = groupSessions(
			[
				session("old", new Date(2026, 10, 1).toISOString()),
				session("now", new Date(2026, 11, 8, 9).toISOString()),
				session("yest", new Date(2026, 11, 7, 9).toISOString()),
			],
			NOW,
		);
		expect(groups.map((group) => group.label)).toEqual(["今天", "昨天", "更早"]);
		expect(groups[0]?.sessions.map((entry) => entry.id)).toEqual(["now"]);
	});

	it("keeps the input order inside a bucket", () => {
		const groups = groupSessions(
			[
				session("a", new Date(2026, 11, 8, 9).toISOString()),
				session("b", new Date(2026, 11, 8, 10).toISOString()),
			],
			NOW,
		);
		expect(groups).toHaveLength(1);
		expect(groups[0]?.sessions.map((entry) => entry.id)).toEqual(["a", "b"]);
	});

	it("returns nothing for an empty list", () => {
		expect(groupSessions([], NOW)).toEqual([]);
	});
});
