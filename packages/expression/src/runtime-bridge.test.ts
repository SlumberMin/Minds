import type { RuntimeEvent } from "@minds/runtime-contract";
import { describe, expect, it } from "vitest";
import { createRuntimeBridge } from "./runtime-bridge";

const tool = (
	callId: string,
	phase: "started" | "updated" | "requires-action" | "finished",
	extra: { exitCode?: number | null; error?: string | null } = {},
): RuntimeEvent => ({ type: "tool-call", event: { callId, phase, tool: "bash", ...extra } });
const turn = (id: string): RuntimeEvent => ({ type: "turn-started", turnId: id });
const yielded = (id: string, status: "completed" | "aborted" | "failed"): RuntimeEvent => ({
	type: "turn-yielded",
	turnId: id,
	status,
	usage: null,
});

function run(events: RuntimeEvent[]) {
	const bridge = createRuntimeBridge("s1");
	return events.flatMap((event, index) => bridge.translate(event, index * 10));
}
const names = (events: RuntimeEvent[]) => run(events).map((e) => e.expression);

describe("runtime bridge", () => {
	it("greets once per session", () => {
		const bound: RuntimeEvent = {
			type: "bound",
			session: { id: "s1" } as never,
		};
		expect(names([bound, bound])).toEqual(["greeting"]);
	});

	it("maps a clean turn to thinking → working → thinking → success", () => {
		expect(
			names([
				turn("t"),
				tool("a", "started"),
				tool("a", "finished", { exitCode: 0 }),
				yielded("t", "completed"),
			]),
		).toEqual(["thinking", "working", "thinking", "idle", "success"]);
	});

	it("does not claim success when a tool failed", () => {
		const out = names([
			turn("t"),
			tool("a", "started"),
			tool("a", "finished", { exitCode: 1 }),
			yielded("t", "completed"),
		]);
		expect(out).not.toContain("success");
	});

	it("celebrates a clean turn that follows a rough one", () => {
		const out = names([
			turn("t1"),
			tool("a", "started"),
			tool("a", "finished", { error: "boom" }),
			yielded("t1", "completed"),
			turn("t2"),
			tool("b", "started"),
			tool("b", "finished", { exitCode: 0 }),
			yielded("t2", "completed"),
		]);
		expect(out.at(-1)).toBe("celebrate");
	});

	it("asks for attention while an approval is pending", () => {
		const out = names([
			turn("t"),
			tool("a", "started"),
			tool("a", "requires-action"),
			tool("a", "updated"),
		]);
		expect(out).toEqual(["thinking", "working", "attention", "working"]);
	});

	it("shows real error text", () => {
		const out = run([
			{ type: "notice", notice: { level: "error", message: "磁盘已满", code: null } },
		]);
		expect(out[0]).toMatchObject({ expression: "error", message: "磁盘已满", trust: "fact" });
	});

	it("reports a crash as an error and settles to idle", () => {
		const out = names([turn("t"), { type: "stopped", reason: "crashed" }]);
		expect(out).toEqual(["thinking", "idle", "error"]);
	});
});
