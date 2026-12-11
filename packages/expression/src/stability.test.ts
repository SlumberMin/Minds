import { describe, expect, it } from "vitest";
import { resolvePersonality } from "./personality";
import { AGENT_EXPRESSIONS, EXPRESSION_INTENSITIES, factEvent } from "./protocol";
import { DEFAULT_PREFERENCES, resolvePlan } from "./resolver";
import { currentExpression, initialScheduler, nextDeadline, schedule } from "./scheduler";

const fact = (e: (typeof AGENT_EXPRESSIONS)[number], now: number) =>
	factEvent(e, { sessionId: "s" }, now);

describe("stability", () => {
	it("merges a burst of duplicate events into one play", () => {
		let state = initialScheduler();
		for (let i = 0; i < 500; i++) state = schedule(state, fact("success", i), i);
		const ids = new Set<string | null>();
		for (let t = 0; t < 500; t += 10) ids.add(currentExpression(state, t).eventId);
		expect(ids.size).toBe(1);
	});

	it("always settles once transients run out", () => {
		let state = initialScheduler();
		let now = 0;
		let seed = 7;
		for (let i = 0; i < 20_000; i++) {
			seed = (seed * 1103515245 + 12345) % 2 ** 31;
			const e = AGENT_EXPRESSIONS[seed % AGENT_EXPRESSIONS.length] ?? "idle";
			now += seed % 400;
			state = schedule(state, fact(e, now), now);
			expect(AGENT_EXPRESSIONS).toContain(currentExpression(state, now).expression);
		}
		state = schedule(state, fact("idle", now), now);
		const later = now + 10 * 60_000;
		expect(nextDeadline(state, later)).toBeNull();
		expect(currentExpression(state, later).expression).toBe("idle");
		// Cooldown memory stays bounded: one entry per expression.
		expect(Object.keys(state.lastAt).length).toBeLessThanOrEqual(AGENT_EXPRESSIONS.length);
	});

	it("lets error interrupt celebrate and does not resume the interrupted moment", () => {
		let state = schedule(initialScheduler(), fact("working", 0), 0);
		state = schedule(state, fact("celebrate", 10), 10);
		state = schedule(state, fact("error", 100), 100);
		expect(currentExpression(state, 150).expression).toBe("error");
		expect(currentExpression(state, 5000).expression).toBe("working");
	});

	it("keeps attention on screen over a later success", () => {
		let state = schedule(initialScheduler(), fact("attention", 0), 0);
		state = schedule(state, fact("success", 10), 10);
		expect(currentExpression(state, 20).expression).toBe("attention");
	});
});

describe("render budget", () => {
	it("never exceeds particle caps or 1.6 energy", () => {
		for (const id of ["rational", "creative", "minimal"] as const) {
			for (const level of ["subtle", "normal", "expressive"] as const) {
				for (const expression of AGENT_EXPRESSIONS) {
					for (const intensity of EXPRESSION_INTENSITIES) {
						const active = { expression, intensity, message: null, eventId: null, since: 0 };
						const prefs = { ...DEFAULT_PREFERENCES, level };
						const core = resolvePlan(active, resolvePersonality(id), prefs, "core");
						const dock = resolvePlan(active, resolvePersonality(id), prefs, "dock");
						expect(core.particleCount).toBeLessThanOrEqual(160);
						expect(dock.particleCount).toBeLessThanOrEqual(40);
						expect(core.energy).toBeLessThanOrEqual(1.6);
					}
				}
			}
		}
	});

	it("idle runs at a low frame rate", () => {
		const active = {
			expression: "idle" as const,
			intensity: "normal" as const,
			message: null,
			eventId: null,
			since: 0,
		};
		const p = resolvePersonality("rational");
		expect(resolvePlan(active, p, DEFAULT_PREFERENCES, "core").fps).toBeLessThanOrEqual(20);
		expect(resolvePlan(active, p, DEFAULT_PREFERENCES, "dock").fps).toBeLessThanOrEqual(10);
	});

	it("stops animating under reduced motion or when disabled", () => {
		const active = {
			expression: "celebrate" as const,
			intensity: "emphatic" as const,
			message: null,
			eventId: null,
			since: 0,
		};
		const p = resolvePersonality("creative");
		expect(
			resolvePlan(active, p, { ...DEFAULT_PREFERENCES, reducedMotion: true }, "core").animate,
		).toBe(false);
		expect(resolvePlan(active, p, { ...DEFAULT_PREFERENCES, enabled: false }, "core").animate).toBe(
			false,
		);
	});
});
