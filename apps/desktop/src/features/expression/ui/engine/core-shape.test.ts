import { AGENT_EXPRESSIONS } from "@minds/expression";
import { describe, expect, it } from "vitest";
import { shapePoint } from "./core-shape";

const params = { energy: 1.6, speed: 2, wobble: 1 };

describe("core shape", () => {
	it("produces finite points for every expression over a long run", () => {
		for (const expression of AGENT_EXPRESSIONS) {
			for (const t of [0, 0.1, 1, 3, 60, 86_400]) {
				for (let i = 0; i < 160; i += 7) {
					const p = shapePoint(expression, i, 160, t, Math.min(t, 10), params);
					expect(p.v.every(Number.isFinite)).toBe(true);
					expect(p.a).toBeGreaterThanOrEqual(0);
					expect(p.a).toBeLessThanOrEqual(1);
				}
			}
		}
	});

	it("gives each expression a distinct silhouette", () => {
		const signature = (e: (typeof AGENT_EXPRESSIONS)[number]) => {
			let sum = 0;
			for (let i = 0; i < 120; i++) {
				const p = shapePoint(e, i, 120, 2, 0.6, { energy: 1, speed: 1, wobble: 0.2 });
				sum += Math.hypot(p.v[0], p.v[1]) + p.v[1] * 0.5;
			}
			return sum / 120;
		};
		const values = AGENT_EXPRESSIONS.map(signature);
		for (let a = 0; a < values.length; a++) {
			for (let b = a + 1; b < values.length; b++) {
				expect(Math.abs((values[a] ?? 0) - (values[b] ?? 0))).toBeGreaterThan(0.005);
			}
		}
	});
});
