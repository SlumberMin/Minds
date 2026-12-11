import { describe, expect, it } from "vitest";
import { capabilityLabel } from "./capability-label";

describe("capabilityLabel", () => {
	it("labels MCP tools by server name", () => {
		expect(capabilityLabel("mcp__anysearch__search")).toBe("AnySearch · 搜索");
		expect(capabilityLabel("mcp__context7__get-library-docs")).toBe("Context7 · 查询文档");
	});

	it("labels ego-browser commands run through bash", () => {
		expect(capabilityLabel("bash", { command: "ego-browser open https://x" })).toBe(
			"ego(lite) · 访问网页",
		);
	});

	it("leaves unrelated tools alone", () => {
		expect(capabilityLabel("read")).toBeNull();
		expect(capabilityLabel("bash", { command: "ls" })).toBeNull();
	});
});
