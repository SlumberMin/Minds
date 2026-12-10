/**
 * Virtualized transcript: renders only visible TurnBlocks using
 * @tanstack/react-virtual with dynamic row heights.
 *
 * The virtualizer measures each row after render and caches the height.
 * Streaming messages grow as content arrives, so the cache is invalidated
 * when the revision changes.
 */

import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useEffect, useRef, useState } from "react";
import type { TimelineTurn } from "../model/timeline";
import type { OpenPathHandler } from "./turn-block";
import { TurnBlock } from "./turn-block";

interface VirtualizedTranscriptProps {
	blocks: readonly TimelineTurn[];
	live: boolean;
	revision: number;
	onOpenPath?: OpenPathHandler;
}

/**
 * Estimate row height for the virtualizer. Real heights are measured after render.
 * Most messages are 100-200px; tool calls and long markdown can be taller.
 */
function estimateHeight(block: TimelineTurn): number {
	if (block.turn == null) return 60;
	const itemCount = block.items.length;
	// Base height + per-item estimate (messages and tool calls)
	return 80 + itemCount * 100;
}

export function VirtualizedTranscript({
	blocks,
	live,
	revision,
	onOpenPath,
}: VirtualizedTranscriptProps) {
	const parentRef = useRef<HTMLDivElement>(null);
	const [heights, setHeights] = useState<Map<string, number>>(new Map());

	const virtualizer = useVirtualizer({
		count: blocks.length,
		getScrollElement: () => parentRef.current,
		estimateSize: (index) => {
			const block = blocks[index];
			if (!block) return 100;
			const key = block.turn?.id ?? `orphan-${index}`;
			return heights.get(key) ?? estimateHeight(block);
		},
		overscan: 5,
	});

	// Measure rendered rows and update the height cache.
	// biome-ignore lint/correctness/useExhaustiveDependencies: revision triggers re-measurement when content grows
	useEffect(() => {
		virtualizer.measure();
	}, [revision, virtualizer]);

	const measureRow = useCallback((key: string, element: HTMLDivElement | null) => {
		if (!element) return;
		const observer = new ResizeObserver(() => {
			const newHeight = element.offsetHeight;
			setHeights((prev) => {
				if (prev.get(key) === newHeight) return prev;
				const next = new Map(prev);
				next.set(key, newHeight);
				return next;
			});
		});
		observer.observe(element);
		return () => observer.disconnect();
	}, []);

	// Auto-scroll to bottom when following and content grows.
	const lastRevision = useRef(-1);
	useEffect(() => {
		if (lastRevision.current === revision) return;
		lastRevision.current = revision;
		const element = parentRef.current;
		if (!element) return;
		// Only auto-scroll if already near the bottom.
		const distanceFromBottom = element.scrollHeight - element.scrollTop - element.clientHeight;
		if (distanceFromBottom < 100) {
			virtualizer.scrollToIndex(blocks.length - 1, { align: "end" });
		}
	}, [revision, blocks.length, virtualizer]);

	return (
		<div ref={parentRef} className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-1 pb-16">
			<div
				style={{
					height: `${virtualizer.getTotalSize()}px`,
					width: "100%",
					position: "relative",
				}}
			>
				{virtualizer.getVirtualItems().map((virtualRow) => {
					const block = blocks[virtualRow.index];
					if (!block) return null;
					const key = block.turn?.id ?? `orphan-${virtualRow.index}`;
					return (
						<div
							key={key}
							data-index={virtualRow.index}
							ref={virtualizer.measureElement}
							style={{
								position: "absolute",
								top: 0,
								left: 0,
								width: "100%",
								transform: `translateY(${virtualRow.start}px)`,
							}}
						>
							<div ref={(el) => void measureRow(key, el)} className="mb-5">
								<TurnBlock
									block={block}
									live={live && virtualRow.index === blocks.length - 1}
									onOpenPath={onOpenPath}
								/>
							</div>
						</div>
					);
				})}
			</div>
		</div>
	);
}
