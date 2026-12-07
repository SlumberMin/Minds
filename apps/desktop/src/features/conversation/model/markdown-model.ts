/**
 * Shared Markdown types for the conversation renderer.
 *
 * `MarkdownBlock` is a typed block model produced by `parseMarkdownBlocks` and
 * rendered by `ui/markdown-block.tsx`. Inline spans nest, so emphasis, code and
 * links compose without ever producing HTML strings.
 */

/** One inline run inside a block: literal text, code, emphasis, or a link. */
export type InlineSpan =
	| { readonly kind: "text"; readonly text: string }
	| { readonly kind: "code"; readonly text: string }
	| { readonly kind: "strong"; readonly spans: InlineSpan[] }
	| { readonly kind: "em"; readonly spans: InlineSpan[] }
	| { readonly kind: "strike"; readonly spans: InlineSpan[] }
	| { readonly kind: "link"; readonly href: string; readonly spans: InlineSpan[] };

export type TableAlignment = "left" | "center" | "right" | null;

interface BlockBase {
	/** Stable identity derived from the absolute source end offset. */
	readonly id: string;
	/** Absolute source end offset of this block. */
	readonly end: number;
	/** Raw source this block was parsed from (may include a synthetic fence). */
	readonly source: string;
}

export type MarkdownBlock =
	| (BlockBase & { readonly kind: "paragraph"; readonly spans: InlineSpan[] })
	| (BlockBase & {
			readonly kind: "heading";
			readonly level: number;
			readonly spans: InlineSpan[];
	  })
	| (BlockBase & {
			readonly kind: "code";
			readonly language: string | null;
			readonly code: string;
	  })
	| (BlockBase & {
			readonly kind: "list";
			readonly ordered: boolean;
			readonly start: number;
			readonly items: InlineSpan[][];
	  })
	| (BlockBase & {
			readonly kind: "table";
			readonly align: TableAlignment[];
			readonly header: InlineSpan[][];
			readonly rows: InlineSpan[][][];
	  })
	| (BlockBase & { readonly kind: "rule" })
	/** Display math or other source shown verbatim, never typeset. */
	| (BlockBase & { readonly kind: "plain"; readonly text: string });

/**
 * A stable chunk of a streaming reply, re-exported under the segmenter's own
 * name so callers do not confuse it with a parsed block.
 */
export interface StreamingBlock {
	readonly end: number;
	readonly content: string;
	readonly id: string;
}

export interface StreamingMarkdownSegments {
	readonly blocks: StreamingBlock[];
	readonly tail: string;
	readonly tailStart: number;
}
