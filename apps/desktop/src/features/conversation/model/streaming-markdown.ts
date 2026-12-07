/**
 * Streaming Markdown segmentation ("stable blocks + mutable tail").
 *
 * A model reply arrives in deltas, so re-parsing the whole text on every frame
 * would throw away work and make finished blocks flicker. This module splits the
 * text into blocks whose source can no longer change, plus one mutable tail that
 * still needs re-parsing. Blocks keep a stable `id` and, when the previous
 * segmentation is supplied, the very same object is reused — so a memoized
 * renderer parses each stable block exactly once.
 *
 * Ported from `nornzach/oh-my-pi-gui` @ 3775e09, `src/renderer/lib/streaming-markdown.ts`
 * (MIT License, Copyright (c) 2026 nornzach).
 *
 * Scope: this is not a CommonMark parser. It implements the streaming half only;
 * the paired renderer understands paragraphs, ATX headings, fenced code with an
 * info string, inline code, `**bold**`, `*italic*`, `~~strikethrough~~`,
 * `[links](https://example.com)`, flat lists and pipe tables. Unsupported
 * constructs (blockquotes, nested lists, images, footnotes, raw HTML, setext
 * headings, reference links) are shown as plain text rather than guessed at.
 * Display math is kept as one stable block and shown as source, not typeset.
 */

import type { FenceState } from "./markdown-lex";
import {
	closesFence,
	LIST_ITEM_RE,
	leadingColumns,
	maskInlineCode,
	openingFence,
} from "./markdown-lex";
import type { StreamingBlock, StreamingMarkdownSegments } from "./markdown-model";

/** Content column a list continuation must reach, or null when not a list. */
function listContentColumn(line: string): number | null {
	if (!LIST_ITEM_RE.test(line)) return null;
	const marker = line.trimStart().split(/[ \t]/, 1)[0] ?? "";
	return leadingColumns(line) + marker.length + 1;
}

/** A lone, possibly-still-growing marker token ("-", "2", "2.") that must not yet end the block. */
const PARTIAL_MARKER_RE = /^(?:[-*+]|\d{1,9}[.)]?)$/;

/** Reuse the previous stable blocks when they still sit intact in the new text. */
function reusable(
	text: string,
	previous: StreamingMarkdownSegments | null | undefined,
): StreamingMarkdownSegments | null {
	if (!previous || previous.tailStart > text.length) return null;
	const intact = previous.blocks.every((block) => {
		const start = block.end - block.content.length;
		return start >= 0 && text.slice(start, block.end) === block.content;
	});
	return intact ? previous : null;
}

/**
 * Split a growing Markdown stream into immutable blocks and one mutable tail.
 *
 * Blank lines are safe promotion points outside fenced code, display math and
 * lists. A closed code/math fence is promoted immediately. A list defers its
 * blank-line boundary until a following line proves the list ended, because an
 * indented continuation or another item still belongs to the same block.
 *
 * Pass the previous result to reuse already-stable block objects and skip
 * re-scanning the stable prefix.
 */
export function segmentStreamingMarkdown(
	text: string,
	previous?: StreamingMarkdownSegments | null,
): StreamingMarkdownSegments {
	const reused = reusable(text, previous);
	const blocks: StreamingBlock[] = reused ? reused.blocks.slice() : [];
	let blockStart = reused ? reused.tailStart : 0;
	let offset = blockStart;
	let fence: FenceState | null = null;
	let displayMath: "$$" | "\\]" | null = null;
	let listColumn: number | null = null;
	let sawFirstLine = false;
	let pendingBoundary: number | null = null;

	const promote = (end: number): void => {
		const content = text.slice(blockStart, end);
		if (content.trim().length > 0) blocks.push({ end, content, id: `md-${end}` });
		blockStart = end;
		sawFirstLine = false;
		listColumn = null;
		pendingBoundary = null;
	};

	while (offset < text.length) {
		const newline = text.indexOf("\n", offset);
		const hasNewline = newline !== -1;
		const end = hasNewline ? newline + 1 : text.length;
		const line = text.slice(offset, hasNewline ? newline : text.length);
		const trimmed = line.trim();
		let closedFence = false;
		let closedMath = false;

		// Resolve a pending list boundary against the FIRST following non-blank
		// line, even one that opens a fence. A bare "2" or "2." may still grow
		// into an item, so it continues the list instead of promoting.
		if (pendingBoundary !== null && trimmed.length > 0) {
			const continuesList =
				LIST_ITEM_RE.test(line) ||
				PARTIAL_MARKER_RE.test(trimmed) ||
				leadingColumns(line) >= (listColumn ?? 0);
			if (!continuesList) promote(pendingBoundary);
			pendingBoundary = null;
		}

		if (fence) {
			if (closesFence(line, fence)) {
				fence = null;
				closedFence = true;
			}
		} else if (!displayMath) {
			fence = openingFence(line);
		}

		if (!fence && !closedFence) {
			if (displayMath === "$$" && trimmed === "$$") {
				displayMath = null;
				closedMath = true;
			} else if (!displayMath) {
				if (trimmed === "$$") displayMath = "$$";
				else if (trimmed.startsWith("\\[")) displayMath = "\\]";
			}
			// A TeX row break (`\\`) before `]` is content, not a closing delimiter.
			if (displayMath === "\\]" && /(?:^|[^\\])(?:\\\\)*\\\]$/.test(trimmed)) {
				displayMath = null;
				closedMath = true;
			}
		}

		if (
			hasNewline &&
			!fence &&
			!displayMath &&
			(closedFence || (closedMath && listColumn === null))
		) {
			promote(end);
		} else if (!fence && !displayMath && !closedFence && !closedMath) {
			if (trimmed.length === 0) {
				if (hasNewline) {
					if (listColumn !== null) {
						if (pendingBoundary === null) pendingBoundary = end;
					} else {
						promote(end);
					}
				}
			} else if (hasNewline && !sawFirstLine) {
				// Classify list-ness only from complete lines — a partial first line
				// ("1.") would freeze a wrong non-list verdict.
				sawFirstLine = true;
				listColumn = listContentColumn(line);
			}
		}

		offset = end;
	}

	return { blocks, tail: text.slice(blockStart), tailStart: blockStart };
}

export interface StreamingTailPresentation {
	/** Markdown that renders cleanly now: unfinished constructs are closed or held back. */
	readonly markdown: string;
	/** An unfinished display-math block, shown as plain text until it closes. */
	readonly plain: string;
}

const TABLE_ROW_RE = /^[ \t]{0,3}\|/;
const TABLE_DELIMITER_RE = /^[ \t]{0,3}\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;
/**
 * A partial last line that would render as a different block than it becomes:
 * a bare heading marker, a list marker still waiting for text, or a run of
 * `-`/`=` that would briefly turn the paragraph above into a setext heading.
 */
const UNSETTLED_LINE_RE = /^[ \t]{0,3}(?:#{1,6}|[-*+]|\d{1,9}[.)]?|-+|=+|>)[ \t]*$/;

/** Offset where the inline context still being written begins: its paragraph or list item. */
function openInlineContextStart(body: string): number {
	const lines = body.split("\n");
	let line = lines.length - 1;
	while (
		line > 0 &&
		!LIST_ITEM_RE.test(lines[line] ?? "") &&
		(lines[line - 1] ?? "").trim() !== ""
	) {
		line--;
	}
	let offset = 0;
	for (let index = 0; index < line; index++) offset += (lines[index]?.length ?? 0) + 1;
	return offset;
}

/**
 * Close emphasis and inline code that the model has opened but not yet closed,
 * so the live tail renders formatted instead of flashing raw `**`/`` ` `` markers.
 */
function closeInlineMarkup(text: string): string {
	// A link or image whose target is still arriving shows only its text, and a
	// half-written HTML tag shows nothing.
	let out = text
		.replace(/!\[[^\]\n]*\](?:\([^)\n]*)?$/, "")
		.replace(/\[([^\]\n]*)\](?:\([^)\n]*)?$/, "$1")
		.replace(/\[([^\]\n]*)$/, "$1")
		.replace(/<\/?[A-Za-z][^>\n]*$/, "");
	// A marker with nothing after it yet would render literally.
	out = out.replace(/(?:^|(?<=\s))(?:\*{1,3}|~{1,2})$/, "");

	const trailing = /\s*$/.exec(out)?.[0] ?? "";
	let body = out.slice(0, out.length - trailing.length);
	const contextStart = openInlineContextStart(body);
	let scan = maskInlineCode(body.slice(contextStart));
	if (scan.openTick) {
		body += "`";
		scan = maskInlineCode(body.slice(contextStart));
	}
	const masked = scan.masked;

	let strong = -1;
	let strike = -1;
	let emphasis = -1;
	for (let index = 0; index < masked.length; index++) {
		const char = masked[index];
		const next = masked[index + 1] ?? "";
		if (char === "~" && next === "~") {
			strike = strike === -1 ? index : -1;
			index++;
		} else if (char === "*" && next === "*") {
			strong = strong === -1 ? index : -1;
			index++;
		} else if (char === "*") {
			const lineHead = masked.slice(masked.lastIndexOf("\n", index - 1) + 1, index);
			if (next === " " && lineHead.trim() === "") continue; // list bullet
			const previous = masked[index - 1] ?? "";
			if (emphasis === -1) {
				if (next && !/\s/.test(next)) emphasis = index;
			} else if (previous && !/\s/.test(previous)) {
				emphasis = -1;
			}
		}
	}
	const opens = [
		{ at: strong, marker: "**" },
		{ at: strike, marker: "~~" },
		{ at: emphasis, marker: "*" },
	]
		.filter((open) => open.at !== -1)
		.sort((left, right) => right.at - left.at);
	return `${body}${opens.map((open) => open.marker).join("")}${trailing}`;
}

/**
 * Prepare the unfinished tail of a streaming reply for formatted display.
 *
 * The tail is rendered as Markdown every frame, so it must never contain a
 * construct that renders differently once more text arrives: an open fence is
 * closed (the code block grows in place), a table waits for its delimiter row,
 * half-written block markers are held back, and unfinished display math stays
 * plain text.
 */
export function presentStreamingTail(tail: string): StreamingTailPresentation {
	if (!tail) return { markdown: "", plain: "" };
	const lines = tail.split("\n");
	let fence: FenceState | null = null;
	let sawFence = false;
	let mathStart = -1;
	let displayMath: "$$" | "\\]" | null = null;
	for (let index = 0; index < lines.length; index++) {
		const line = lines[index] ?? "";
		const trimmed = line.trim();
		if (fence) {
			if (closesFence(line, fence)) fence = null;
			continue;
		}
		if (!displayMath) {
			const opened = openingFence(line);
			if (opened) {
				fence = opened;
				sawFence = true;
				continue;
			}
			if (trimmed === "$$") {
				displayMath = "$$";
				mathStart = index;
			} else if (trimmed.startsWith("\\[")) {
				displayMath = "\\]";
				mathStart = index;
			}
			if (displayMath === "\\]" && /(?:^|[^\\])(?:\\\\)*\\\]$/.test(trimmed)) displayMath = null;
		} else if (
			(displayMath === "$$" && trimmed === "$$") ||
			(displayMath === "\\]" && /(?:^|[^\\])(?:\\\\)*\\\]$/.test(trimmed))
		) {
			displayMath = null;
		}
	}

	if (fence) {
		const separator = tail.endsWith("\n") ? "" : "\n";
		return { markdown: `${tail}${separator}${fence.marker.repeat(fence.length)}`, plain: "" };
	}
	if (displayMath) {
		return {
			markdown: lines.slice(0, mathStart).join("\n"),
			plain: lines.slice(mathStart).join("\n"),
		};
	}

	let end = lines.length;
	const lastLine = lines[end - 1] ?? "";
	if (UNSETTLED_LINE_RE.test(lastLine)) end--;
	// A table renders only once its delimiter row is complete; until then its
	// rows would show as a paragraph of pipes.
	let tableStart = end;
	while (tableStart > 0 && TABLE_ROW_RE.test(lines[tableStart - 1] ?? "")) tableStart--;
	if (tableStart < end) {
		const delimiter = tableStart + 1;
		const delimiterComplete =
			delimiter < lines.length - 1 && TABLE_DELIMITER_RE.test(lines[delimiter] ?? "");
		if (!delimiterComplete) end = tableStart;
	}
	const kept = lines.slice(0, end).join("\n");
	if (sawFence) return { markdown: kept, plain: "" };
	return { markdown: closeInlineMarkup(kept), plain: "" };
}
