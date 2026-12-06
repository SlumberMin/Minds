import { describe, expect, it } from "vitest";
import { cn } from "./cn";

describe("cn", () => {
	it("joins class names", () => {
		expect(cn("a", "b")).toBe("a b");
	});

	it("drops falsy values", () => {
		expect(cn("a", false, undefined, "b")).toBe("a b");
	});

	it("resolves tailwind conflicts with the last value winning", () => {
		expect(cn("px-2", "px-4")).toBe("px-4");
		expect(cn("text-sm", "text-lg")).toBe("text-lg");
	});

	it("keeps unrelated classes when merging", () => {
		expect(cn("px-2 py-1", "px-4")).toBe("py-1 px-4");
	});
});
