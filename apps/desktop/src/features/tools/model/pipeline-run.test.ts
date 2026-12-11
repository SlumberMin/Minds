import { describe, expect, it } from "vitest";
import { runPipeline, topoOrder } from "./pipeline-run";

const nodes = [
	{ id: "a", toolId: "t1" },
	{ id: "b", toolId: "t2" },
	{ id: "c", toolId: "t3" },
];

describe("topoOrder", () => {
	it("orders by edges", () => {
		expect(
			topoOrder(nodes, [
				{ from: "b", to: "a" },
				{ from: "a", to: "c" },
			]),
		).toEqual(["b", "a", "c"]);
	});
	it("detects cycles", () => {
		expect(
			topoOrder(nodes, [
				{ from: "a", to: "b" },
				{ from: "b", to: "a" },
			]),
		).toBeNull();
	});
});

describe("runPipeline", () => {
	it("passes upstream output as input", async () => {
		const calls: [string, unknown][] = [];
		const result = await runPipeline(
			nodes.slice(0, 2),
			[{ from: "a", to: "b" }],
			async (toolId, args) => {
				calls.push([toolId, args]);
				return `${toolId}-out`;
			},
			() => {},
		);
		expect(result.ok).toBe(true);
		expect(calls).toEqual([
			["t1", {}],
			["t2", { input: "t1-out" }],
		]);
	});
	it("stops and skips the rest on failure", async () => {
		const statuses: string[] = [];
		const result = await runPipeline(
			nodes,
			[
				{ from: "a", to: "b" },
				{ from: "b", to: "c" },
			],
			async (toolId) => {
				if (toolId === "t2") throw new Error("boom");
				return null;
			},
			(id, status) => statuses.push(`${id}:${status}`),
		);
		expect(result.ok).toBe(false);
		expect(statuses).toContain("b:failed");
		expect(statuses).toContain("c:skipped");
	});
});
