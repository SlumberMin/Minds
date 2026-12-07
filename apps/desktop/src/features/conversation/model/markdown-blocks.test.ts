import { describe, expect, it } from "vitest";
import { parseMarkdownBlocks } from "./markdown-blocks";
import { parseInline } from "./markdown-inline";

describe("parseInline", () => {
	it("keeps plain text as one span", () => {
		expect(parseInline("hello world")).toEqual([{ kind: "text", text: "hello world" }]);
	});

	it("parses inline code", () => {
		expect(parseInline("use `npm`")).toEqual([
			{ kind: "text", text: "use " },
			{ kind: "code", text: "npm" },
		]);
	});

	it("parses nested emphasis", () => {
		const spans = parseInline("**bold *and italic* here**");
		expect(spans[0]?.kind).toBe("strong");
		if (spans[0]?.kind === "strong") {
			expect(spans[0].spans.some((span) => span.kind === "em")).toBe(true);
		}
	});

	it("does not nest when the closing run is ambiguous", () => {
		// `***` closes bold at the first two markers, leaving a literal `*`.
		// Documented limitation: we do not implement CommonMark's delimiter runs.
		const spans = parseInline("**bold *and italic***");
		expect(spans[0]?.kind).toBe("strong");
	});

	it("parses links and rejects unsafe schemes", () => {
		expect(parseInline("[docs](https://example.com)")[0]).toEqual({
			kind: "link",
			href: "https://example.com",
			spans: [{ kind: "text", text: "docs" }],
		});
		expect(parseInline("[bad](javascript:alert(1))")[0]?.kind).toBe("text");
	});

	it("leaves images as text rather than guessing", () => {
		expect(parseInline("![alt](https://example.com/a.png)")[0]?.kind).toBe("text");
	});

	it("treats backticks as literal when unclosed", () => {
		expect(parseInline("a `b")).toEqual([{ kind: "text", text: "a `b" }]);
	});

	it("honours backslash escapes", () => {
		expect(parseInline("\\*not em\\*")).toEqual([{ kind: "text", text: "*not em*" }]);
	});
});

describe("parseMarkdownBlocks", () => {
	it("parses a heading with its level", () => {
		const [block] = parseMarkdownBlocks("## Title\n");
		expect(block).toMatchObject({ kind: "heading", level: 2 });
	});

	it("parses a fenced code block with a language", () => {
		const [block] = parseMarkdownBlocks("```ts\nconst a = 1;\n```\n");
		expect(block).toMatchObject({ kind: "code", language: "ts", code: "const a = 1;" });
	});

	it("parses an unordered list", () => {
		const [block] = parseMarkdownBlocks("- one\n- two\n");
		expect(block).toMatchObject({ kind: "list", ordered: false });
		if (block?.kind === "list") expect(block.items).toHaveLength(2);
	});

	it("parses an ordered list and keeps its start number", () => {
		const [block] = parseMarkdownBlocks("3. three\n4. four\n");
		expect(block).toMatchObject({ kind: "list", ordered: true, start: 3 });
	});

	it("parses a table with alignment", () => {
		const [block] = parseMarkdownBlocks("| a | b |\n| :-- | --: |\n| 1 | 2 |\n");
		expect(block).toMatchObject({ kind: "table", align: ["left", "right"] });
		if (block?.kind === "table") {
			expect(block.header).toHaveLength(2);
			expect(block.rows).toHaveLength(1);
		}
	});

	it("parses a horizontal rule", () => {
		const [block] = parseMarkdownBlocks("---\n");
		expect(block?.kind).toBe("rule");
	});

	it("keeps display math as a plain block instead of typesetting it", () => {
		const [block] = parseMarkdownBlocks("$$\nx^2\n$$\n");
		expect(block).toMatchObject({ kind: "plain", text: "x^2" });
	});

	it("gives blocks a stable id derived from the end offset", () => {
		// The paragraph ends at local offset 6; the trailing blank line is not
		// part of it, so the id is startOffset + that end.
		const [block] = parseMarkdownBlocks("hello\n\n", 100);
		expect(block?.id).toBe("md-106");
		expect(block?.end).toBe(106);
	});

	it("parses multiple paragraphs separated by blank lines", () => {
		const blocks = parseMarkdownBlocks("one\n\ntwo\n\nthree\n");
		expect(blocks).toHaveLength(3);
		expect(blocks.every((block) => block.kind === "paragraph")).toBe(true);
	});

	it("treats a line of dashes as a rule, not a paragraph", () => {
		const blocks = parseMarkdownBlocks("text\n\n---\n\nmore\n");
		expect(blocks.map((block) => block.kind)).toEqual(["paragraph", "rule", "paragraph"]);
	});

	it("does not treat an inline pipe row as a table without a delimiter", () => {
		const [block] = parseMarkdownBlocks("| not a table |\n");
		expect(block?.kind).toBe("paragraph");
	});
});
