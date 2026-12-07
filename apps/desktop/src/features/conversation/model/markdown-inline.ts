/**
 * Inline Markdown parser: code spans, emphasis, strikethrough and links.
 *
 * Produces nested `InlineSpan`s rather than HTML, so no model output can ever
 * become markup. Unknown syntax stays literal text — the parser never guesses.
 */
import type { InlineSpan } from "./markdown-model";

const SAFE_LINK_RE = /^(?:https?:\/\/|mailto:|#)/;
const ESCAPABLE_RE = /[\\`*_[\]()~#|>-]/;

interface InlineMatch {
	readonly span: InlineSpan;
	readonly next: number;
}

function nestedSpan(kind: "strong" | "em" | "strike", inner: string): InlineSpan | null {
	// Emphasis must hug non-space content on both sides, as in CommonMark.
	if (inner.trim().length === 0) return null;
	if (/^\s/.test(inner) || /\s$/.test(inner)) return null;
	return { kind, spans: parseInline(inner) };
}

function matchDelimited(
	text: string,
	index: number,
	marker: string,
	kind: "strong" | "em" | "strike",
): InlineMatch | null {
	const open = index + marker.length;
	const close = text.indexOf(marker, open);
	if (close === -1) return null;
	const span = nestedSpan(kind, text.slice(open, close));
	if (!span) return null;
	return { span, next: close + marker.length };
}

function matchLink(text: string, index: number): InlineMatch | null {
	// `![alt](url)` is an image, which is out of scope: leave it as text.
	if (index > 0 && text[index - 1] === "!") return null;
	const link = /^\[([^\]\n]*)\]\(([^()\s]*)\)/.exec(text.slice(index));
	if (!link) return null;
	const label = link[1];
	const href = link[2];
	if (label === undefined || href === undefined || !SAFE_LINK_RE.test(href)) return null;
	return {
		span: { kind: "link", href, spans: parseInline(label) },
		next: index + link[0].length,
	};
}

function matchInline(text: string, index: number): InlineMatch | null {
	const char = text[index];
	const next = text[index + 1] ?? "";
	if (char === "*" && next === "*") return matchDelimited(text, index, "**", "strong");
	if (char === "~" && next === "~") return matchDelimited(text, index, "~~", "strike");
	if (char === "*") return matchDelimited(text, index, "*", "em");
	if (char === "[") return matchLink(text, index);
	return null;
}

/** Parse inline spans. Unknown syntax stays literal text. */
export function parseInline(text: string): InlineSpan[] {
	const spans: InlineSpan[] = [];
	let buffer = "";
	let index = 0;
	const flush = (): void => {
		if (buffer.length === 0) return;
		spans.push({ kind: "text", text: buffer });
		buffer = "";
	};

	while (index < text.length) {
		const char = text[index] ?? "";
		const next = text[index + 1] ?? "";

		if (char === "\\" && ESCAPABLE_RE.test(next)) {
			buffer += next;
			index += 2;
			continue;
		}

		if (char === "`") {
			let run = 0;
			while (text[index + run] === "`") run++;
			const marker = "`".repeat(run);
			const close = text.indexOf(marker, index + run);
			if (close !== -1 && close > index + run) {
				flush();
				spans.push({ kind: "code", text: text.slice(index + run, close) });
				index = close + run;
				continue;
			}
			// Unclosed code span: keep the ticks literal.
			buffer += marker;
			index += run;
			continue;
		}

		const match = matchInline(text, index);
		if (match) {
			flush();
			spans.push(match.span);
			index = match.next;
			continue;
		}

		buffer += char;
		index++;
	}

	flush();
	return spans;
}
