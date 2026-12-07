import { describe, expect, it } from "vitest";
import { presentStreamingTail, segmentStreamingMarkdown } from "./streaming-markdown";

describe("segmentStreamingMarkdown", () => {
	it("keeps everything in the tail until a blank line arrives", () => {
		const segments = segmentStreamingMarkdown("Hello");
		expect(segments.blocks).toHaveLength(0);
		expect(segments.tail).toBe("Hello");
	});

	it("promotes a paragraph once a blank line closes it", () => {
		const segments = segmentStreamingMarkdown("First paragraph.\n\nSecond");
		expect(segments.blocks).toHaveLength(1);
		expect(segments.blocks[0]?.content).toBe("First paragraph.\n\n");
		expect(segments.tail).toBe("Second");
	});

	it("does not split inside a fenced code block", () => {
		const text = "```ts\nconst a = 1;\n\nconst b = 2;\n```\n";
		const segments = segmentStreamingMarkdown(text);
		// The blank line inside the fence must not promote a partial block.
		expect(segments.blocks).toHaveLength(1);
		expect(segments.blocks[0]?.content).toContain("const b = 2;");
		expect(segments.tail).toBe("");
	});

	it("keeps an unclosed fence in the tail", () => {
		const segments = segmentStreamingMarkdown("intro\n\n```ts\nlet x = 1;\n");
		expect(segments.blocks).toHaveLength(1);
		expect(segments.tail).toContain("```ts");
	});

	it("keeps a list in the tail until something proves it ended", () => {
		// A blank line cannot end a list on its own: the next line may still be an
		// indented continuation or another item. The list therefore stays mutable,
		// which is correct — the final parse still sees the whole list.
		const segments = segmentStreamingMarkdown("- one\n\n- two\n\n");
		expect(segments.blocks).toHaveLength(0);
		expect(segments.tail).toContain("- two");

		// A plain paragraph after a blank line does prove the list ended, so both
		// the list and the paragraph become stable.
		const ended = segmentStreamingMarkdown("- one\n\nnot a list\n\n");
		expect(ended.blocks).toHaveLength(2);
		expect(ended.blocks[0]?.content).toContain("- one");
		expect(ended.blocks[1]?.content).toContain("not a list");
	});

	it("promotes a closed fence immediately even without a following blank line", () => {
		const segments = segmentStreamingMarkdown("```\ncode\n```\nafter");
		expect(segments.blocks).toHaveLength(1);
		expect(segments.blocks[0]?.content).toBe("```\ncode\n```\n");
		expect(segments.tail).toBe("after");
	});

	it("reuses the same block objects when the stable prefix is unchanged", () => {
		const first = segmentStreamingMarkdown("One.\n\nTwo");
		const second = segmentStreamingMarkdown("One.\n\nTwo and more", first);
		expect(second.blocks[0]).toBe(first.blocks[0]);
	});

	it("starts over when the stable prefix no longer matches", () => {
		const first = segmentStreamingMarkdown("One.\n\nTwo");
		const second = segmentStreamingMarkdown("Completely different\n\n", first);
		expect(second.blocks[0]).not.toBe(first.blocks[0]);
	});

	it("never promotes an empty block", () => {
		const segments = segmentStreamingMarkdown("\n\n\n\n");
		expect(segments.blocks).toHaveLength(0);
	});

	it("keeps a table's rows together while it is still growing", () => {
		const segments = segmentStreamingMarkdown("| a | b |\n| - | - |\n| 1 | 2 |");
		expect(segments.blocks).toHaveLength(0);
		expect(segments.tail).toContain("| 1 | 2 |");
	});
});

describe("presentStreamingTail", () => {
	it("closes an open fence so the code block renders instead of flashing raw", () => {
		const result = presentStreamingTail("```ts\nlet x = 1;");
		expect(result.markdown).toBe("```ts\nlet x = 1;\n```");
	});

	it("holds back a bare heading marker that has no text yet", () => {
		expect(presentStreamingTail("Intro\n#").markdown).toBe("Intro");
	});

	it("holds back a table until its delimiter row is complete", () => {
		const result = presentStreamingTail("| a | b |");
		expect(result.markdown).toBe("");
	});

	it("renders a table once the delimiter row arrives", () => {
		const result = presentStreamingTail("| a | b |\n| - | - |\n");
		expect(result.markdown).toContain("| a | b |");
	});

	it("closes an unmatched bold marker so it does not render literally", () => {
		const result = presentStreamingTail("some **bold");
		expect(result.markdown).toBe("some **bold**");
	});

	it("keeps unfinished display math as plain text", () => {
		const result = presentStreamingTail("before\n$$\nx^2");
		expect(result.plain).toContain("$$");
		expect(result.markdown).toBe("before");
	});

	it("returns empty output for an empty tail", () => {
		expect(presentStreamingTail("")).toEqual({ markdown: "", plain: "" });
	});
});
