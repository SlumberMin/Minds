import { LocateFixed, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { type SearchHit, searchSessions } from "../../../bridge";

interface SessionSearchProps {
	value: string;
	onChange: (value: string) => void;
	canLocate: boolean;
	onLocate: () => void;
}

export function SessionSearch({ value, onChange, canLocate, onLocate }: SessionSearchProps) {
	return (
		<div className="flex shrink-0 items-center gap-1 px-3 pt-1 pb-2">
			<label className="session-search-field flex h-7 min-w-0 flex-1 items-center gap-1.5 rounded-md px-2">
				<Search size={14} strokeWidth={1.5} aria-hidden="true" className="shrink-0" />
				<input
					type="search"
					value={value}
					placeholder="搜索工作区或对话"
					aria-label="搜索工作区或对话"
					className="w-full min-w-0 text-xs text-foreground outline-none placeholder:text-muted-foreground"
					onChange={(event) => onChange(event.target.value)}
					onKeyDown={(event) => {
						if (event.key === "Escape" && value && !event.nativeEvent.isComposing) {
							event.preventDefault();
							event.stopPropagation();
							onChange("");
						}
					}}
				/>
			</label>
			<button
				type="button"
				aria-label="定位当前对话"
				title={canLocate ? "定位当前对话" : "当前对话还没有记录"}
				disabled={!canLocate}
				onClick={onLocate}
				className="minds-pressable flex size-7 shrink-0 items-center justify-center rounded-md text-muted-foreground enabled:hover:bg-sidebar-accent enabled:hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
			>
				<LocateFixed size={16} strokeWidth={1.5} aria-hidden="true" />
			</button>
		</div>
	);
}

type Hits = Map<string, SearchHit[]>;
const EMPTY: Hits = new Map();

/** Local folder and title matches stay usable while the transcript search runs. */
export function useSessionSearch(query: string) {
	const [result, setResult] = useState<{ query: string; hits: Hits | null }>();
	const current = result?.query === query ? result.hits : undefined;
	useEffect(() => {
		if (current !== undefined) return;
		setResult(undefined);
		if (!query) return;
		let cancelled = false;
		const timer = setTimeout(async () => {
			try {
				const found = await searchSessions(query);
				if (cancelled) return;
				const hits: Hits = new Map();
				for (const hit of found) {
					const existing = hits.get(hit.sessionId);
					if (existing) existing.push(hit);
					else hits.set(hit.sessionId, [hit]);
				}
				setResult({ query, hits });
			} catch {
				if (!cancelled) setResult({ query, hits: null });
			}
		}, 180);
		return () => {
			cancelled = true;
			clearTimeout(timer);
		};
	}, [query, current]);

	return {
		hits: current ?? EMPTY,
		searching: !!query && current === undefined,
		failed: current === null,
		retry: () => setResult(undefined),
	};
}
