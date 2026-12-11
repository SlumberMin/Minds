import { describe, expect, it } from "vitest";
import { claimedEvent, factEvent } from "./protocol";
import { currentExpression, initialScheduler, nextDeadline, schedule } from "./scheduler";

const fact = (expression: Parameters<typeof factEvent>[0], now: number, message?: string) =>
	factEvent(expression, { sessionId: "s1", message: message ?? null }, now);

describe("scheduler", () => {
	it("falls back to idle with nothing scheduled", () => {
		expect(currentExpression(initialScheduler(), 0).expression).toBe("idle");
	});

	it("returns to the sustained state after a transient ends", () => {
		let state = schedule(initialScheduler(), fact("working", 0), 0);
		state = schedule(state, fact("success", 100), 100);
		expect(currentExpression(state, 200).expression).toBe("success");
		expect(nextDeadline(state, 200)).toBe(1600);
		expect(currentExpression(state, 1700).expression).toBe("working");
	});

	it("lets higher priority interrupt and ignores lower priority while playing", () => {
		let state = schedule(initialScheduler(), fact("greeting", 0), 0);
		state = schedule(state, fact("error", 100, "exit 1"), 100);
		expect(currentExpression(state, 150).expression).toBe("error");
		state = schedule(state, fact("success", 200), 200);
		expect(currentExpression(state, 250)).toMatchObject({ expression: "error", message: "exit 1" });
	});

	it("lets attention outrank a lower transient", () => {
		let state = schedule(initialScheduler(), fact("success", 0), 0);
		state = schedule(state, fact("attention", 10), 10);
		expect(currentExpression(state, 20).expression).toBe("attention");
	});

	it("debounces repeated success", () => {
		let state = schedule(initialScheduler(), fact("success", 0), 0);
		const first = currentExpression(state, 10).eventId;
		state = schedule(state, fact("success", 300), 300);
		expect(currentExpression(state, 310).eventId).toBe(first);
	});

	it("updates a sustained state without restarting it", () => {
		let state = schedule(initialScheduler(), fact("thinking", 0), 0);
		state = schedule(state, fact("thinking", 500, "我好像发现了一个线索。"), 500);
		expect(currentExpression(state, 600)).toMatchObject({
			since: 0,
			message: "我好像发现了一个线索。",
		});
	});

	it("clears the sustained state on idle", () => {
		let state = schedule(initialScheduler(), fact("working", 0), 0);
		state = schedule(state, fact("idle", 10), 10);
		expect(currentExpression(state, 20).expression).toBe("idle");
	});
});

describe("trust", () => {
	it("refuses claimed success, celebrate, error and attention", () => {
		for (const expression of ["success", "celebrate", "error", "attention"] as const) {
			expect(claimedEvent(expression, {}, 0)).toBeNull();
		}
	});

	it("caps claimed intensity at normal", () => {
		expect(claimedEvent("thinking", { intensity: "emphatic" }, 0)).toMatchObject({
			intensity: "normal",
			trust: "claimed",
		});
	});
});
