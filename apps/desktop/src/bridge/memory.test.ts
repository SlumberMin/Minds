import { describe, expect, it } from "vitest";
import { parseMemories, parseMemoryHits, parseMemoryOp } from "./memory";

describe("memory bridge", () => {
	it("reads memories, hits and ops", () => {
		const memory = { id: "a", title: "t", body: "b", invalid: false };
		expect(parseMemories([memory])).toHaveLength(1);
		expect(parseMemoryHits([{ memory, score: 1.5 }])[0]?.score).toBe(1.5);
		expect(parseMemoryOp({ op: "add", id: "a" })).toEqual({ op: "add", id: "a" });
		expect(parseMemoryOp({ op: "noop" })).toEqual({ op: "noop" });
	});

	it("rejects malformed payloads rather than guessing", () => {
		expect(() => parseMemories({})).toThrow();
		expect(() => parseMemories([{ id: "a", title: "t", body: "b" }])).toThrow();
		expect(() => parseMemoryOp({ op: "delete", id: "a" })).toThrow();
	});
});
