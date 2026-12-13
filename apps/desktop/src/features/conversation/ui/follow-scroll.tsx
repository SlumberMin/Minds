import { ArrowDown } from "lucide-react";
import {
	createContext,
	type ReactNode,
	useCallback,
	useLayoutEffect,
	useRef,
	useState,
} from "react";
import { initialFollowState, jumpToLatest, updateFollow } from "../model/scroll-follow";
import { OnReveal } from "./transcript-disclosure";

/** Both list modes scroll this element. A callback ref also notifies a virtual
 * list mounted before the parent element's ref is attached. */
export const TranscriptViewport = createContext<HTMLDivElement | null>(null);

export function FollowScroll({ children }: { children: ReactNode }) {
	const [viewport, setViewport] = useState<HTMLDivElement | null>(null);
	const content = useRef<HTMLDivElement>(null);
	const [showJump, setShowJump] = useState(false);
	// Scroll and resize can arrive in one frame, before React commits the button.
	const state = useRef(initialFollowState);
	const lastTop = useRef(0);

	// Expanding an activity expresses the same intent as scrolling up.
	// Preserve the button's position instead of skipping to the last row.
	const readDetails = useCallback(() => {
		state.current = { following: false, showJump: true };
		setShowJump(true);
	}, []);

	const sync = useCallback(
		(event: "scroll" | "resize" | "jump") => {
			if (!viewport) return;
			// A resize may arrive before a user's scroll event, or a queued
			// scroll from our own write may arrive after more text has appeared.
			const delta = viewport.scrollTop - lastTop.current;
			const reason =
				delta < -1
					? "user-scrolled-up"
					: event === "scroll" && delta > 0
						? "user-scrolled-down"
						: "content-grew";
			const next =
				event === "jump" ? jumpToLatest() : updateFollow(viewport, reason, state.current);
			if (next.showJump !== state.current.showJump) setShowJump(next.showJump);
			state.current = next;
			if (next.following && event !== "scroll") {
				viewport.scrollTop = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
			}
			lastTop.current = viewport.scrollTop;
		},
		[viewport],
	);

	useLayoutEffect(() => {
		if (!viewport || !content.current) return;
		// The first measurement may already be many screens tall. A resize
		// preserves the prior intent, even when a delta exceeds the threshold.
		sync("resize");
		const observer = new ResizeObserver(() => {
			if (viewport.clientHeight) sync("resize");
		});
		observer.observe(content.current);
		observer.observe(viewport);
		return () => observer.disconnect();
	}, [viewport, sync]);

	return (
		<div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
			<div
				ref={setViewport}
				className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-1"
				onScroll={() => sync("scroll")}
			>
				<div ref={content} className="flow-root">
					<TranscriptViewport.Provider value={viewport}>
						<OnReveal.Provider value={readDetails}>{children}</OnReveal.Provider>
					</TranscriptViewport.Provider>
				</div>
			</div>
			{showJump && (
				<button
					type="button"
					onClick={() => sync("jump")}
					aria-label="回到最新"
					title="回到最新"
					className="minds-pill minds-jump absolute bottom-3 left-1/2 z-10 inline-flex size-9 -translate-x-1/2 items-center justify-center rounded-full border border-border bg-card text-foreground hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none active:bg-muted"
				>
					<ArrowDown size={16} strokeWidth={1.5} aria-hidden="true" />
				</button>
			)}
		</div>
	);
}
