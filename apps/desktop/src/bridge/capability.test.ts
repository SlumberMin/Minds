import { describe, expect, it } from "vitest";
import { parseCapabilities } from "./capability";

const manifest = (id: string) => ({ id, name: id, kind: "mcp", policy: { summary: "s" } });

describe("parseCapabilities", () => {
	it("reads ready and failed entries", () => {
		const out = parseCapabilities([
			{ manifest: manifest("a"), status: { state: "ready" } },
			{ manifest: manifest("b"), status: { state: "failed", check: "live-test", reason: "429" } },
			{ manifest: manifest("c"), status: { state: "verifying", passed: ["installed"] } },
		]);
		expect(out.map((e) => e.state)).toEqual(["ready", "failed", "verifying"]);
		expect(out[1]?.failure).toBe("live-test：429");
		expect(out[2]?.passed).toEqual(["installed"]);
	});

	it("rejects unknown states", () => {
		expect(() =>
			parseCapabilities([{ manifest: manifest("a"), status: { state: "magic" } }]),
		).toThrow();
	});
});
