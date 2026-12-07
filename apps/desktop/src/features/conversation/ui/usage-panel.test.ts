import { describe, expect, it } from "vitest";
import { formatCost, formatTokens } from "./usage-panel";

describe("formatTokens", () => {
	it("shows small counts exactly", () => {
		expect(formatTokens(0)).toBe("0");
		expect(formatTokens(999)).toBe("999");
	});

	it("abbreviates thousands", () => {
		expect(formatTokens(1000)).toBe("1.0k");
		expect(formatTokens(16577)).toBe("16.6k");
	});

	it("abbreviates millions", () => {
		expect(formatTokens(2_500_000)).toBe("2.5M");
	});
});

describe("formatCost", () => {
	it("says zero plainly", () => {
		expect(formatCost(0)).toBe("$0");
	});

	it("keeps four decimals below a cent", () => {
		// Three decimals would read as $0.005 and hide the difference between
		// two cheap turns.
		expect(formatCost(0.00504)).toBe("$0.0050");
	});

	it("keeps three decimals below a dollar", () => {
		expect(formatCost(0.123)).toBe("$0.123");
	});

	it("keeps two decimals above a dollar", () => {
		expect(formatCost(12.345)).toBe("$12.35");
	});
});
