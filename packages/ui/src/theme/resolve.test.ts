import { describe, expect, it } from "vitest";
import { resolveMode } from "./resolve";

describe("resolveMode", () => {
	it("passes explicit modes through", () => {
		expect(resolveMode("light", true)).toBe("light");
		expect(resolveMode("dark", false)).toBe("dark");
	});

	it("follows the system preference in system mode", () => {
		expect(resolveMode("system", true)).toBe("dark");
		expect(resolveMode("system", false)).toBe("light");
	});
});
