import { describe, expect, it } from "vitest";
import { parseCheckPresets, parseCheckResult } from "./checks";

describe("check bridge", () => {
	it("reads presets and a real result", () => {
		expect(parseCheckPresets([{ id: "script:test", label: "bun run test" }])).toHaveLength(1);
		const result = parseCheckResult({
			id: "t",
			status: "failed",
			exitCode: 3,
			durationMs: 10,
			output: "x",
		});
		expect(result.exitCode).toBe(3);
	});

	it("rejects an unknown status rather than guessing", () => {
		expect(() =>
			parseCheckResult({ id: "t", status: "ok", exitCode: 0, durationMs: 1, output: "" }),
		).toThrow();
		expect(() => parseCheckPresets({})).toThrow();
	});
});
