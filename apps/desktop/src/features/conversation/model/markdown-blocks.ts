/**
 * Block-level Markdown parser for the conversation view.
 *
 * Not CommonMark. It parses the subset model replies use in practice:
 * paragraphs, ATX headings, fenced code with an info string, flat ordered /
 * unordered lists, pipe tables with an alignment row, and horizontal rules.
 *
 * Everything else is rendered honestly as text: blockquotes, nested lists,
 * images, setext headings, raw HTML, reference links and footnotes are not
 * interpreted. Display math (`$$…$$` / `\[…\]`) becomes a `plain` block so its
 * source stays readable, but it is never typeset.
 */

import { parseInline } from "./markdown-inline";
import {
	closesFence,
	LIST_ITEM_RE,
	leadingColumns,
	maskInlineCode,
	ORDERED_ITEM_RE,
	openingFence,
} from "./markdown-lex";
import type { InlineSpan, MarkdownBlock, TableAlignment } from "./markdown-model";

const HEADING_RE = /^[ \t]{0,3}(#{1,6})[ \t]+(.*)$/;
const RULE_RE = /^[ \t]{0,3}(?:(?:\*[ \t]*){3,}|(?:-[ \t]*){3,}|(?:_[ \t]*){3,})$/;
const TABLE_ROW_RE = /^[ \t]{0,3}\|/;
const TABLE_DELIMITER_RE = /^[ \t]{0,3}\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$/;
const TABLE_CELL_RE = /^:?-+:?$/;

/** `Omit` over a union collapses to shared keys; distribute it instead. */
type BlockBody = MarkdownBlock extends infer Block
	? Block extends MarkdownBlock
		? Omit<Block, "id" | "end" | "source">
		: never
	: never;

function splitTableRow(line: string): string[] {
	const trimmed = line.trim();
	const body = trimmed.startsWith("|") ? trimmed.slice(1) : trimmed;
	const inner = body.endsWith("|") ? body.slice(0, -1) : body;
	const { masked } = maskInlineCode(inner);
	const cells: string[] = [];
	let last = 0;
	for (let index = 0; index < masked.length; index++) {
		if (masked[index] !== "|") continue;
		cells.push(inner.slice(last, index));
		last = index + 1;
	}
	cells.push(inner.slice(last));
	return cells.map((cell) => cell.trim());
}

function alignmentOf(cell: string): TableAlignment {
	const trimmed = cell.trim();
	if (!TABLE_CELL_RE.test(trimmed)) return null;
	const left = trimmed.startsWith(":");
	const right = trimmed.endsWith(":");
	if (left && right) return "center";
	if (left) return "left";
	if (right) return "right";
	return null;
}

function tableAlignments(delimiter: string): TableAlignment[] | null {
	const cells = splitTableRow(delimiter);
	if (cells.length === 0 || !cells.every((cell) => TABLE_CELL_RE.test(cell))) return null;
	return cells.map(alignmentOf);
}

function isTableStart(lines: string[], index: number): boolean {
	const header = lines[index] ?? "";
	const delimiter = lines[index + 1] ?? "";
	if (!TABLE_ROW_RE.test(header) || !TABLE_DELIMITER_RE.test(delimiter)) return false;
	const alignments = tableAlignments(delimiter);
	if (!alignments) return false;
	return splitTableRow(header).length === alignments.length;
}

function isDisplayMathStart(line: string): boolean {
	const trimmed = line.trim();
	return trimmed === "$$" || trimmed.startsWith("\\[");
}

function isMathEnd(line: string, math: "$$" | "\\]"): boolean {
	if (math === "$$") return line.trim() === "$$";
	// A TeX row break (`\\`) before `]` is content, not a closing delimiter.
	return /(?:^|[^\\])(?:\\\\)*\\\]$/.test(line.trim());
}

function isBlockStart(lines: string[], index: number): boolean {
	const line = lines[index] ?? "";
	return (
		openingFence(line) !== null ||
		HEADING_RE.test(line) ||
		RULE_RE.test(line) ||
		LIST_ITEM_RE.test(line) ||
		isDisplayMathStart(line) ||
		isTableStart(lines, index)
	);
}

/**
 * Parse a chunk of Markdown source into blocks.
 *
 * `startOffset` is the chunk's offset inside the whole message; it only feeds
 * block ids and `end` values so blocks stay addressable across deltas.
 */
export function parseMarkdownBlocks(source: string, startOffset = 0): MarkdownBlock[] {
	const lines = source.split("\n");
	const starts: number[] = [];
	let cursor = 0;
	for (const line of lines) {
		starts.push(cursor);
		cursor += line.length + 1;
	}
	const endAt = (lineIndex: number): number =>
		lineIndex < starts.length ? (starts[lineIndex] ?? source.length) : source.length;
	const blocks: MarkdownBlock[] = [];

	const push = (startLine: number, endLine: number, rest: BlockBody): void => {
		const localStart = starts[startLine] ?? 0;
		const end = Math.min(endAt(endLine), source.length);
		blocks.push({
			...rest,
			id: `md-${startOffset + end}`,
			end: startOffset + end,
			source: source.slice(localStart, end),
		} as MarkdownBlock);
	};

	let index = 0;
	while (index < lines.length) {
		const line = lines[index] ?? "";
		const trimmed = line.trim();
		if (trimmed.length === 0) {
			index++;
			continue;
		}

		const fence = openingFence(line);
		if (fence) {
			const info = line.replace(/^[ \t]{0,3}(?:`{3,}|~{3,})/, "").trim();
			const language = info.length > 0 ? (info.split(/\s+/, 1)[0] ?? null) : null;
			const code: string[] = [];
			let next = index + 1;
			let closed = false;
			while (next < lines.length && !closesFence(lines[next] ?? "", fence)) {
				code.push(lines[next] ?? "");
				next++;
			}
			if (next < lines.length) {
				closed = true;
				next++;
			}
			push(index, next, { kind: "code", language, code: code.join("\n") });
			index = Math.max(next, index + 1);
			if (!closed) break;
			continue;
		}

		if (isDisplayMathStart(line)) {
			const math = trimmed === "$$" ? "$$" : "\\]";
			let next = index + 1;
			while (next < lines.length && !isMathEnd(lines[next] ?? "", math)) next++;
			const body = lines.slice(index + 1, Math.min(next, lines.length)).join("\n");
			const after = next < lines.length ? next + 1 : next;
			push(index, after, { kind: "plain", text: body });
			index = Math.max(after, index + 1);
			continue;
		}

		const heading = HEADING_RE.exec(line);
		if (heading) {
			const level = Math.min(6, heading[1]?.length ?? 1);
			const content = (heading[2] ?? "").replace(/[ \t]+#+[ \t]*$/, "");
			push(index, index + 1, { kind: "heading", level, spans: parseInline(content) });
			index++;
			continue;
		}

		if (RULE_RE.test(line)) {
			push(index, index + 1, { kind: "rule" });
			index++;
			continue;
		}

		if (isTableStart(lines, index)) {
			const header = splitTableRow(line);
			const align = tableAlignments(lines[index + 1] ?? "") ?? [];
			let next = index + 2;
			const rows: InlineSpan[][][] = [];
			while (next < lines.length && TABLE_ROW_RE.test(lines[next] ?? "")) {
				rows.push(splitTableRow(lines[next] ?? "").map(parseInline));
				next++;
			}
			push(index, next, {
				kind: "table",
				align,
				header: header.map(parseInline),
				rows,
			});
			index = next;
			continue;
		}

		if (LIST_ITEM_RE.test(line)) {
			const ordered = ORDERED_ITEM_RE.test(line);
			const startNumber = ordered ? Number(ORDERED_ITEM_RE.exec(line)?.[1] ?? 1) : 1;
			const marker = line.trimStart().split(/[ \t]/, 1)[0] ?? "";
			const contentColumn = leadingColumns(line) + marker.length + 1;
			const items: string[][] = [];
			let next = index;
			let lastContent = index;
			while (next < lines.length) {
				const itemLine = lines[next] ?? "";
				if (itemLine.trim().length === 0) {
					// A blank line only ends the list if nothing indented follows.
					let lookahead = next + 1;
					while (lookahead < lines.length && (lines[lookahead] ?? "").trim().length === 0) {
						lookahead++;
					}
					const candidate = lines[lookahead] ?? "";
					const continues =
						LIST_ITEM_RE.test(candidate) || leadingColumns(candidate) >= contentColumn;
					if (!continues) break;
					next = lookahead;
					continue;
				}
				const isItem = LIST_ITEM_RE.test(itemLine) && ORDERED_ITEM_RE.test(itemLine) === ordered;
				if (isItem) {
					items.push([itemLine.replace(LIST_ITEM_RE, "")]);
					lastContent = next;
					next++;
					continue;
				}
				if (items.length > 0 && leadingColumns(itemLine) >= contentColumn) {
					(items[items.length - 1] as string[]).push(itemLine.trim());
					lastContent = next;
					next++;
					continue;
				}
				break;
			}
			push(index, lastContent + 1, {
				kind: "list",
				ordered,
				start: startNumber,
				items: items.map((itemLines) => parseInline(itemLines.join("\n"))),
			});
			index = Math.max(next, index + 1);
			continue;
		}

		let next = index + 1;
		while (next < lines.length) {
			const candidate = lines[next] ?? "";
			if (candidate.trim().length === 0 || isBlockStart(lines, next)) break;
			next++;
		}
		const paragraph = lines.slice(index, next).join("\n");
		push(index, next, { kind: "paragraph", spans: parseInline(paragraph) });
		index = next;
	}

	return blocks;
}
