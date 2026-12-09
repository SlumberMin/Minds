import { describe, expect, it } from "vitest";
import { isReplayGap } from "./session-stream";

describe("replay gap", () => {
	it("recognises only the bridge's incomplete-replay notice", () => {
		const notice = (code: string | null) => ({
			type: "notice" as const,
			notice: { level: "warning" as const, message: "x", code },
		});
		expect(isReplayGap(notice("replay.incomplete"))).toBe(true);
		expect(isReplayGap(notice("omp.startup"))).toBe(false);
		expect(isReplayGap(notice(null))).toBe(false);
	});
});
