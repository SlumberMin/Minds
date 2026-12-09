import { ArrowDown } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
	type FollowState,
	initialFollowState,
	jumpToLatest,
	updateFollow,
} from "../model/scroll-follow";

interface FollowScrollProps {
	children: React.ReactNode;
	/**
	 * Bumps whenever content grows. Compared against a ref inside the layout
	 * effect, so it can drive the behaviour without being an "unused" dependency.
	 */
	revision: number;
	className?: string;
}

/**
 * Scroll container that follows streaming output without fighting the user.
 *
 * Follows while the reader is at the bottom; stops the moment they scroll up and
 * offers a "jump to latest" button. The decision logic lives in `scroll-follow`
 * and is unit-tested, so the rules are not implied by DOM behaviour alone.
 */
export function FollowScroll({ children, revision, className }: FollowScrollProps) {
	const containerRef = useRef<HTMLDivElement | null>(null);
	// `-1` rather than the first revision: the first content render must count as
	// growth, otherwise a freshly opened session never scrolls to the bottom.
	const lastRevision = useRef(-1);
	const [state, setState] = useState<FollowState>(initialFollowState);

	const read = useCallback(() => {
		const element = containerRef.current;
		if (!element) return null;
		return {
			scrollTop: element.scrollTop,
			scrollHeight: element.scrollHeight,
			clientHeight: element.clientHeight,
		};
	}, []);

	// A plain effect, not a layout effect: the browser has not laid the new
	// content out yet when a layout effect runs, so `scrollHeight` is still the
	// old value and the scroll assignment is silently clamped. Running after the
	// commit is what makes the jump land at the real bottom.
	useEffect(() => {
		const element = containerRef.current;
		const current = read();
		if (!element || !current) return;

		const grew = lastRevision.current !== revision;
		lastRevision.current = revision;

		const next = updateFollow(current);
		if (next.following !== state.following || next.showJump !== state.showJump) {
			setState(next);
		}
		// A reader who scrolled up keeps their position even as content arrives.
		if (next.following && grew) {
			// Next frame: Markdown blocks and code fences settle their height
			// after the commit, so scroll again once they have.
			const pin = () => {
				if (containerRef.current) {
					containerRef.current.scrollTop = containerRef.current.scrollHeight;
				}
			};
			pin();
			requestAnimationFrame(pin);
		}
	}, [revision, read, state.following, state.showJump]);

	const onScroll = useCallback(() => {
		const current = read();
		if (!current) return;
		setState(updateFollow(current));
	}, [read]);

	const jump = useCallback(() => {
		const element = containerRef.current;
		if (!element) return;
		element.scrollTop = element.scrollHeight;
		setState(jumpToLatest());
	}, []);

	return (
		<div className="relative flex min-h-0 flex-1 flex-col">
			<div
				ref={containerRef}
				onScroll={onScroll}
				className={
					className ?? "min-h-0 flex-1 space-y-5 overflow-y-auto overscroll-contain px-1 pb-16"
				}
			>
				{children}
			</div>
			{state.showJump && (
				<button
					type="button"
					onClick={jump}
					aria-label="回到最新"
					title="回到最新"
					className="minds-pill minds-jump absolute bottom-3 left-1/2 z-10 inline-flex size-9 -translate-x-1/2 items-center justify-center rounded-full border border-border bg-card text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				>
					<ArrowDown size={16} strokeWidth={2} aria-hidden="true" />
				</button>
			)}
		</div>
	);
}
