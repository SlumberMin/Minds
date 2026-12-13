// biome-ignore-all lint/suspicious/noArrayIndexKey: every list here is positional and immutable
import { memo, type ReactNode } from "react";
import type { InlineSpan, MarkdownBlock, TableAlignment } from "../model/markdown-model";
import { CopyButton } from "./copy-button";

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
				<code className="rounded-sm border border-border/60 bg-code px-1 py-px font-mono text-[0.88em] break-words">
					{span.text}
				</code>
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

const HEADING_TAGS = ["h1", "h2", "h3", "h4", "h5", "h6"] as const;

function Heading({
	level,
	className,
	children,
}: {
	level: number;
	className: string;
	children: ReactNode;
}) {
	const Tag = HEADING_TAGS[Math.min(Math.max(level, 1), 6) - 1] ?? "h6";
	return <Tag className={className}>{children}</Tag>;
}

function alignClass(align: TableAlignment): string {
	return align === "center" ? "text-center" : align === "right" ? "text-right" : "text-left";
}

function BlockView({ block, tail }: { block: MarkdownBlock; tail?: ReactNode }) {
	switch (block.kind) {
		case "paragraph":
			return (
				<p>
					<Inline spans={block.spans} />
					{tail}
				</p>
			);
		case "heading": {
			const size =
				block.level <= 1
					? "text-lg font-semibold tracking-tight"
					: block.level === 2
						? "text-base font-semibold tracking-tight"
						: block.level === 3
							? "text-sm font-semibold"
							: "text-sm font-medium text-muted-foreground";
			return (
				<Heading level={block.level} className={`${size} pt-2 leading-snug first:pt-0`}>
					<Inline spans={block.spans} />
					{tail}
				</Heading>
			);
		}
		case "code":
			return (
				<div className="group/code overflow-hidden rounded-lg border border-border bg-code">
					<div className="flex h-7 items-center justify-between gap-2 border-b border-border pr-1 pl-3">
						<span className="truncate font-mono text-xs text-muted-foreground">
							{block.language || "text"}
						</span>
						<CopyButton
							text={block.code}
							label="复制代码"
							className="minds-pressable rounded-md px-1.5 py-0.5 text-xs text-muted-foreground opacity-70 transition-opacity group-hover/code:opacity-100 hover:bg-accent focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
						/>
					</div>
					<pre className="overflow-x-auto px-3 py-2.5 font-mono text-xs leading-relaxed">
						<code>{block.code}</code>
					</pre>
				</div>
			);
		case "list": {
			const items = block.items.map((spans, index) => (
				// Items are positional; the list itself is immutable once promoted.
				<li key={`item-${index}`}>
					<Inline spans={spans} />
					{index === block.items.length - 1 && tail}
				</li>
			));
			return block.ordered ? (
				<ol
					start={block.start}
					className="ml-5 list-decimal space-y-1 marker:text-muted-foreground marker:tabular-nums"
				>
					{items}
				</ol>
			) : (
				<ul className="ml-5 list-disc space-y-1 marker:text-muted-foreground">{items}</ul>
			);
		}
		case "table":
			return (
				<div className="overflow-x-auto rounded-lg border border-border">
					<table className="w-full border-collapse text-xs tabular-nums [&_tbody_tr:last-child_td]:border-b-0">
						<thead>
							<tr>
								{block.header.map((cell, index) => (
									<th
										key={`head-${index}`}
										className={`border-b border-border bg-muted/60 px-2.5 py-1.5 font-medium ${alignClass(block.align[index] ?? null)}`}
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
											className={`border-b border-border px-2.5 py-1.5 ${alignClass(block.align[cellIndex] ?? null)}`}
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
			return <hr className="my-1 border-border" />;
		case "plain":
			return (
				<pre className="overflow-x-auto font-mono text-xs whitespace-pre-wrap text-muted-foreground">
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
export const MarkdownBlockView = memo(BlockView);

/** Keep the live caret on the same line as prose. For e.g. a code fence
 * use a separate line so that copying the code never picks up decoration. */
export function MarkdownBody({
	blocks,
	tail,
}: {
	blocks: readonly MarkdownBlock[];
	tail?: ReactNode;
}) {
	const last = blocks.at(-1);
	const inline = last?.kind === "paragraph" || last?.kind === "heading" || last?.kind === "list";
	return (
		<div className="space-y-3 text-sm leading-relaxed break-words">
			{blocks.map((block) => (
				<MarkdownBlockView
					key={block.id}
					block={block}
					tail={inline && block === last ? tail : undefined}
				/>
			))}
			{!inline && tail}
		</div>
	);
}
