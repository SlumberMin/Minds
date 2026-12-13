import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useContext } from "react";
import type { TimelineWindow } from "../model/message-window";
import type { TurnPhase } from "../model/turn-activity";
import { TranscriptViewport } from "./follow-scroll";
import { type OpenPathHandler, TurnBlock } from "./turn-block";

interface VirtualizedTranscriptProps extends TimelineWindow {
	phase: TurnPhase;
	onOpenPath?: OpenPathHandler;
}

/** Use the same viewport and jump button as a short conversation. TanStack
 * measures the rows and preserves the first visible key when prepending. */
export function VirtualizedTranscript({
	blocks,
	hidden,
	expand,
	phase,
	onOpenPath,
}: VirtualizedTranscriptProps) {
	const viewport = useContext(TranscriptViewport);
	const getItemKey = useCallback((index: number) => blocks[index]?.key ?? index, [blocks]);
	const virtualizer = useVirtualizer({
		count: blocks.length,
		getItemKey,
		getScrollElement: () => viewport,
		initialOffset: () => viewport?.scrollTop ?? 0,
		// A hundred folded calls still occupy one line. Only measured rows
		// should pick up the height of an expanded activity or a long answer.
		estimateSize: () => 180,
		anchorTo: "end",
		// Keep the prepend anchor, but let FollowScroll alone decide whether
		// a height change should pin the bottom. Distance is always >= 0.
		scrollEndThreshold: -1,
		paddingStart: hidden ? 48 : 0,
		paddingEnd: 64,
		gap: 20,
		overscan: 5,
	});

	return (
		<div
			className="relative w-full [overflow-anchor:none]"
			style={{ height: virtualizer.getTotalSize() }}
		>
			{hidden > 0 && (
				<button
					type="button"
					onClick={expand}
					className="minds-pressable absolute inset-x-0 top-0 h-8 cursor-pointer rounded-md px-3 text-xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none active:bg-muted"
				>
					加载更早的记录（还有 {hidden} 轮）
				</button>
			)}
			{virtualizer.getVirtualItems().map((row) => {
				const block = blocks[row.index];
				if (!block) return null;
				return (
					<div
						key={row.key}
						data-index={row.index}
						ref={virtualizer.measureElement}
						className="absolute inset-x-0 top-0"
						style={{ transform: `translateY(${row.start}px)` }}
					>
						<TurnBlock
							block={block}
							phase={row.index === blocks.length - 1 ? phase : null}
							onOpenPath={onOpenPath}
						/>
					</div>
				);
			})}
		</div>
	);
}
