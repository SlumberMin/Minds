/**
 * Lexical helpers shared by the streaming segmenter and the Markdown parser.
 *
 * These are deliberately line-oriented and allocation-light: the segmenter runs
 * on every stream delta, so it may only look at structure markers, never at
 * inline content.
 */

export interface FenceState {
	readonly marker: "`" | "~";
	readonly length: number;
}

/** Opening fence of a line, or null when the line is not a fence opener. */
export function openingFence(line: string): FenceState | null {
	const match = /^[ \t]{0,3}(`{3,}|~{3,})/.exec(line);
	const fence = match?.[1];
	if (!fence) return null;
	const marker = fence[0];
	if (marker !== "`" && marker !== "~") return null;
	return { marker, length: fence.length };
}

/** Does this line close the given fence? */
export function closesFence(line: string, fence: FenceState): boolean {
	const candidate = line.replace(/^[ \t]{0,3}/, "");
	let length = 0;
	while (candidate[length] === fence.marker) length++;
	return length >= fence.length && candidate.slice(length).trim().length === 0;
}

export const LIST_ITEM_RE = /^[ \t]{0,3}(?:[-*+]|\d{1,9}[.)])[ \t]/;
/** Ordered item; group 1 is the start number, which list rendering must keep. */
export const ORDERED_ITEM_RE = /^[ \t]{0,3}(\d{1,9})[.)][ \t]/;

/** Approximate visual columns of the line's leading whitespace (tab = 4). */
export function leadingColumns(line: string): number {
	let columns = 0;
	for (const ch of line) {
		if (ch === " ") columns++;
		else if (ch === "\t") columns += 4 - (columns % 4);
		else break;
	}
	return columns;
}

/** Collapse inline code spans to same-length filler so their content is never read as markup. */
export function maskInlineCode(line: string): { masked: string; openTick: boolean } {
	let masked = "";
	let index = 0;
	while (index < line.length) {
		if (line[index] !== "`") {
			masked += line[index];
			index++;
			continue;
		}
		let run = 0;
		while (line[index + run] === "`") run++;
		const fence = "`".repeat(run);
		const close = line.indexOf(fence, index + run);
		if (close === -1) return { masked: masked + line.slice(index), openTick: true };
		masked += " ".repeat(close + run - index);
		index = close + run;
	}
	return { masked, openTick: false };
}
