import { describe, expect, it } from "vitest";
import { parseArgs, parsePairs, validServerName } from "./mcp-form";

describe("parsePairs", () => {
	it("parses KEY=value lines and keeps '=' inside values", () => {
		expect(parsePairs("A=1\nB=two=three")).toEqual([
			["A", "1"],
			["B", "two=three"],
		]);
	});

	it("drops blank lines and entries without a key", () => {
		expect(parsePairs("\n  \n=novalue-key\nGOOD=x")).toEqual([["GOOD", "x"]]);
	});

	it("trims whitespace around keys and values", () => {
		expect(parsePairs("  TOKEN  =  abc  ")).toEqual([["TOKEN", "abc"]]);
	});
});

describe("parseArgs", () => {
	it("drops blank lines and trims each argument", () => {
		expect(parseArgs(" -y \n\n  server  ")).toEqual(["-y", "server"]);
	});
});

describe("validServerName", () => {
	it("matches the OMP schema", () => {
		expect(validServerName("filesystem")).toBe(true);
		expect(validServerName("my.server-1")).toBe(true);
	});
	it("rejects names OMP would reject", () => {
		expect(validServerName("")).toBe(false);
		expect(validServerName("bad name")).toBe(false);
		expect(validServerName("x".repeat(101))).toBe(false);
	});
});
