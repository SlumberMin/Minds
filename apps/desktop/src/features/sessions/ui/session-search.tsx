import { useEffect, useState } from "react";
import { type SearchHit, searchSessions } from "../../../bridge";

interface SessionSearchProps {
	/** Called with the session a hit belongs to. */
	onOpen: (sessionId: string) => void;
	/** Reports the current query, so the caller can swap views while it runs. */
	onQueryChange?: (query: string) => void;
}

/**
 * Full-text search across every session.
 *
 * Debounced: the scan itself is ~2 ms, but typing a word should not run eight of
 * them, and a stale result arriving after a newer keystroke would flicker the
 * list. A hit's excerpt shows why it matched, which is the difference between a
 * result list and a list of file names.
 */
export function SessionSearch({ onOpen, onQueryChange }: SessionSearchProps) {
	const [needle, setNeedle] = useState("");
	const [hits, setHits] = useState<SearchHit[]>([]);
	const [searching, setSearching] = useState(false);

	useEffect(() => {
		onQueryChange?.(needle);
	}, [needle, onQueryChange]);

	useEffect(() => {
		const trimmed = needle.trim();
		if (trimmed.length === 0) {
			setHits([]);
			return;
		}
		let cancelled = false;
		// Wait for a pause rather than scanning per keystroke.
		const timer = setTimeout(() => {
			setSearching(true);
			void (async () => {
				try {
					const found = await searchSessions(trimmed);
					if (!cancelled) setHits(found);
				} catch {
					if (!cancelled) setHits([]);
				} finally {
					if (!cancelled) setSearching(false);
				}
			})();
		}, 180);
		return () => {
			cancelled = true;
			clearTimeout(timer);
		};
	}, [needle]);

	return (
		<div className="flex min-h-0 flex-col">
			<div className="px-3 pt-2 pb-1.5">
				<input
					type="search"
					value={needle}
					placeholder="搜索所有会话…"
					aria-label="搜索所有会话"
					className="minds-field h-7 w-full rounded-full border border-border bg-background/60 px-3 text-2xs outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/30"
					onChange={(event) => setNeedle(event.target.value)}
				/>
			</div>

			{needle.trim().length > 0 && (
				<div className="min-h-0 flex-1 overflow-y-auto pb-2">
					{searching ? (
						<p className="px-3 py-2 text-2xs text-muted-foreground" aria-busy="true">
							正在搜索…
						</p>
					) : hits.length === 0 ? (
						<p className="px-3 py-2 text-2xs text-muted-foreground">没有找到。</p>
					) : (
						<ul className="minds-stagger flex flex-col gap-0.5">
							{hits.map((hit) => (
								<li key={`${hit.sessionId}:${hit.entryId}`} className="minds-enter">
									<button
										type="button"
										className="minds-pressable mx-1.5 w-[calc(100%-12px)] rounded-lg px-2.5 py-1.5 text-left hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
										onClick={() => onOpen(hit.sessionId)}
									>
										<span className="flex items-baseline gap-2 text-2xs text-muted-foreground">
											<span>{hit.role === "user" ? "你" : "AI"}</span>
											{hit.timestamp && (
												<span className="truncate">{hit.timestamp.slice(0, 10)}</span>
											)}
										</span>
										<span className="mt-0.5 line-clamp-2 block text-2xs leading-relaxed">
											{hit.excerpt}
										</span>
									</button>
								</li>
							))}
						</ul>
					)}
				</div>
			)}
		</div>
	);
}
