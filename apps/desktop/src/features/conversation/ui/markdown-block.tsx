// biome-ignore-all lint/suspicious/noArrayIndexKey: every list here is positional and immutable
import { memo } from "react";
import type { InlineSpan, MarkdownBlock, TableAlignment } from "../model/markdown-model";

/**
 * Renders the block model from `parseMarkdownBlocks`.
 *
 * Deliberately not a general Markdown renderer: no raw HTML, no `dangerously`
 * anything. Links are plain anchors with `rel="noreferrer noopener"`; everything
 * else becomes text nodes, so model output cannot inject markup.
 *
 * Stable blocks are memoised by the caller (see `MessageItem`), so each block is
 * parsed once even though the message keeps streaming.
 *
 * Every list here is positional and immutable: a block is parsed once and never
 * reordered or spliced, so the index IS the identity. Content would be wrong as
 * a key — repeated table cells and list items are common.
 */

function Inline({ spans }: { spans: readonly InlineSpan[] }) {
	return (
		<>
			{spans.map((span, index) => (
				<InlineSpanView key={`${span.kind}-${index}`} span={span} />
			))}
		</>
	);
}

function InlineSpanView({ span }: { span: InlineSpan }) {
	switch (span.kind) {
		case "text":
			return <>{span.text}</>;
		case "code":
			return (
				<code className="rounded bg-code px-1 py-0.5 font-mono text-[0.92em]">{span.text}</code>
			);
		case "strong":
			return (
				<strong className="font-semibold">
					<Inline spans={span.spans} />
				</strong>
			);
		case "em":
			return (
				<em>
					<Inline spans={span.spans} />
				</em>
			);
		case "strike":
			return (
				<s>
					<Inline spans={span.spans} />
				</s>
			);
		case "link":
			return (
				<a
					href={span.href}
					target="_blank"
					rel="noreferrer noopener"
					className="underline decoration-border underline-offset-2 hover:decoration-foreground"
				>
					<Inline spans={span.spans} />
				</a>
			);
	}
}

function alignClass(align: TableAlignment): string {
	return align === "center" ? "text-center" : align === "right" ? "text-right" : "text-left";
}

function BlockView({ block }: { block: MarkdownBlock }) {
	switch (block.kind) {
		case "paragraph":
			return (
				<p>
					<Inline spans={block.spans} />
				</p>
			);
		case "heading": {
			const size =
				block.level <= 2
					? "text-base font-semibold"
					: block.level === 3
						? "text-sm font-semibold"
						: "text-sm font-medium";
			return (
				<p className={`${size} mt-1`}>
					<Inline spans={block.spans} />
				</p>
			);
		}
		case "code":
			return (
				<div className="overflow-hidden rounded-lg border border-border bg-code">
					{block.language && (
						<div className="border-b border-border px-3 py-1 font-mono text-2xs text-muted-foreground">
							{block.language}
						</div>
					)}
					<pre className="overflow-x-auto px-3 py-2 font-mono text-2xs leading-relaxed">
						<code>{block.code}</code>
					</pre>
				</div>
			);
		case "list": {
			const items = block.items.map((spans, index) => (
				// Items are positional; the list itself is immutable once promoted.
				<li key={`item-${index}`}>
					<Inline spans={spans} />
				</li>
			));
			return block.ordered ? (
				<ol start={block.start} className="ml-5 list-decimal space-y-1">
					{items}
				</ol>
			) : (
				<ul className="ml-5 list-disc space-y-1">{items}</ul>
			);
		}
		case "table":
			return (
				<div className="overflow-x-auto">
					<table className="w-full border-collapse text-2xs">
						<thead>
							<tr>
								{block.header.map((cell, index) => (
									<th
										key={`head-${index}`}
										className={`border-b border-border px-2 py-1 font-medium ${alignClass(block.align[index] ?? null)}`}
									>
										<Inline spans={cell} />
									</th>
								))}
							</tr>
						</thead>
						<tbody>
							{block.rows.map((row, rowIndex) => (
								<tr key={`row-${rowIndex}`}>
									{row.map((cell, cellIndex) => (
										<td
											key={`cell-${cellIndex}`}
											className={`border-b border-border px-2 py-1 ${alignClass(block.align[cellIndex] ?? null)}`}
										>
											<Inline spans={cell} />
										</td>
									))}
								</tr>
							))}
						</tbody>
					</table>
				</div>
			);
		case "rule":
			return <hr className="border-border" />;
		case "plain":
			return (
				<pre className="overflow-x-auto font-mono text-2xs whitespace-pre-wrap text-muted-foreground">
					{block.text}
				</pre>
			);
	}
}

/**
 * One stable block. Memoised on the block object: the segmenter reuses object
 * identity for blocks that can no longer change, so this skips re-rendering —
 * and, more importantly, re-parsing — everything above the tail.
 */
export const MarkdownBlockView = memo(BlockView, (previous, next) => previous.block === next.block);

/** Renders a whole set of blocks. */
export function MarkdownBody({ blocks }: { blocks: readonly MarkdownBlock[] }) {
	return (
		<div className="space-y-2.5 text-sm leading-relaxed">
			{blocks.map((block) => (
				<MarkdownBlockView key={block.id} block={block} />
			))}
		</div>
	);
}
