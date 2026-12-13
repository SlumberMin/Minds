import { ChevronRight } from "lucide-react";
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { SessionSummaryDto } from "../../../bridge";
import { onSessionsChanged } from "../../../bridge/session-events";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { filterSessionGroups, type SessionGroup } from "../model/session-groups";
import { useSessionListStore } from "../model/session-list-store";
import { useSessionGroups } from "../model/use-session-groups";
import { SessionRow } from "./session-row";
import { SessionSearch, useSessionSearch } from "./session-search";
import "./session-list.css";

interface SessionListProps {
	activeId: string | null;
	onOpen: (session: SessionSummaryDto) => void;
	onShowBranches: (session: SessionSummaryDto) => void;
}

function liveLabelOf(phase: string): string | null {
	if (phase === "streaming") return "运行中";
	if (phase === "awaiting-input") return "等待你处理";
	return null;
}

export function SessionList({ activeId, onOpen, onShowBranches }: SessionListProps) {
	const { phase, sessions, error, load, collapsed, setCollapsed } = useSessionListStore();
	const conversationPhase = useConversationStore((state) => state.phase);
	const groups = useSessionGroups(sessions);
	const [value, setValue] = useState("");
	const query = value.trim();
	const search = useSessionSearch(query);
	const results = useMemo(
		() => filterSessionGroups(groups, query, search.hits),
		[groups, query, search.hits],
	);
	const [foldedResults, setFoldedResults] = useState(new Set<string>());
	const list = useRef<HTMLDivElement>(null);
	const prefix = useId();
	const activeKey = groups.find((group) => group.sessions.some((row) => row.id === activeId))?.key;
	const [scrollTarget, setScrollTarget] = useState<string | null>(null);

	// A switch from the command palette must not leave the selected row filtered out.
	useEffect(() => {
		if (activeId) {
			setValue("");
			setFoldedResults(new Set());
		}
		void load();
	}, [load, activeId]);

	useEffect(() => {
		let unlisten: (() => void) | null = null;
		let disposed = false;
		void onSessionsChanged(() => {
			void load();
		}).then((stop) => {
			if (disposed) stop?.();
			else unlisten = stop;
		});
		return () => {
			disposed = true;
			unlisten?.();
		};
	}, [load]);

	// Reveal once on selection or late arrival, never on every file change.
	const reveal = useCallback(() => {
		if (!activeId || !activeKey) return;
		setCollapsed(activeKey, false);
		setScrollTarget(activeId);
	}, [activeId, activeKey, setCollapsed]);
	useLayoutEffect(reveal, [reveal]);
	useLayoutEffect(() => {
		if (!scrollTarget || scrollTarget !== activeId || query) return;
		list.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest" });
		setScrollTarget(null);
	}, [scrollTarget, activeId, query]);

	// Search has its own temporary folds. Clearing it restores the browsing state.
	const changeQuery = (next: string) => {
		setValue(next);
		setFoldedResults(new Set());
		if (list.current && next.trim()) list.current.scrollTop = 0;
	};
	const toggle = (key: string) => {
		if (!query) {
			setCollapsed(key, !collapsed.has(key));
			return;
		}
		const next = new Set(foldedResults);
		if (next.has(key)) next.delete(key);
		else next.add(key);
		setFoldedResults(next);
	};

	if (phase === "idle" || (phase === "loading" && !sessions.length)) {
		return (
			<div className="px-3 py-2" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取对话记录…</span>
				<ul className="mt-2 flex flex-col gap-2" aria-hidden="true">
					{[0, 1, 2].map((row) => (
						<li key={row} className="minds-skeleton h-3 w-3/4 rounded" />
					))}
				</ul>
			</div>
		);
	}

	if (phase === "error") {
		return (
			<div className="px-3 py-2">
				<p role="alert" className="text-2xs wrap-anywhere text-destructive">
					对话记录读取失败：{error}
				</p>
				<Retry onClick={() => void load()} />
			</div>
		);
	}

	if (!sessions.length) {
		return (
			<p className="px-3 py-2 text-xs text-muted-foreground">
				还没有对话。发出第一条消息后会出现在这里。
			</p>
		);
	}

	return (
		<div className="session-list flex min-h-0 flex-1 flex-col">
			<SessionSearch
				value={value}
				onChange={changeQuery}
				canLocate={!!activeKey}
				onLocate={() => {
					changeQuery("");
					reveal();
				}}
			/>
			<div ref={list} className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
				{search.searching && (
					<p className="p-2 text-2xs text-muted-foreground" aria-busy="true">
						正在搜索消息…
					</p>
				)}
				{search.failed && (
					<div role="alert" className="p-2 text-xs text-muted-foreground">
						消息搜索失败，仍可搜索工作区和对话标题。
						<Retry onClick={search.retry} />
					</div>
				)}
				{!results.length && !search.searching && !search.failed && (
					<p role="status" className="p-2 text-xs text-muted-foreground">
						没有找到对话。试试其他关键词。
					</p>
				)}
				{results.map((group, index) => {
					const folded = (query ? foldedResults : collapsed).has(group.key);
					const id = `${prefix}-${index}`;
					return (
						<section key={group.key} aria-labelledby={`${id}-heading`} className="mb-1">
							<GroupHeading
								id={id}
								group={group}
								folded={folded}
								active={
									group.key === activeKey && group.sessions.some((row) => row.id === activeId)
								}
								onToggle={() => toggle(group.key)}
							/>
							<ul id={id} hidden={folded}>
								{!folded &&
									group.sessions.map((session) => (
										<SessionRow
											key={session.id}
											session={session}
											active={session.id === activeId}
											liveLabel={session.id === activeId ? liveLabelOf(conversationPhase) : null}
											hits={search.hits.get(session.id)}
											onOpen={() => {
												if (query) {
													changeQuery("");
													if (session.id === activeId) reveal();
												}
												onOpen(session);
											}}
											onRenamed={() => void load()}
											onShowBranches={() => onShowBranches(session)}
											onDeleted={() => void load()}
										/>
									))}
							</ul>
						</section>
					);
				})}
			</div>
		</div>
	);
}

function GroupHeading({
	id,
	group,
	folded,
	active,
	onToggle,
}: {
	id: string;
	group: SessionGroup;
	folded: boolean;
	active: boolean;
	onToggle: () => void;
}) {
	return (
		<h3 id={`${id}-heading`} className="sticky top-0 z-10 bg-sidebar">
			<button
				type="button"
				className="session-group-toggle minds-pressable flex w-full items-center gap-1.5 rounded-md px-2 py-1.5 text-left text-xs font-medium text-muted-foreground hover:bg-sidebar-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				aria-controls={id}
				aria-expanded={!folded}
				title={group.path || "这些对话没有记录工作目录"}
				onClick={onToggle}
			>
				<ChevronRight size={14} strokeWidth={1.5} aria-hidden="true" className="shrink-0" />
				<span className="min-w-0 flex-1">
					<span className="block truncate">{group.label}</span>
					{group.pathHint && (
						<span className="block truncate text-2xs font-normal">{group.pathHint}</span>
					)}
				</span>
				{folded && active && <span className="shrink-0 text-2xs">当前对话</span>}
				<span className="shrink-0 text-2xs font-normal tabular-nums">
					{group.sessions.length}
					<span className="sr-only"> 条对话</span>
				</span>
			</button>
		</h3>
	);
}

function Retry({ onClick }: { onClick: () => void }) {
	return (
		<button
			type="button"
			className="minds-pressable rounded-md px-2 py-1 text-xs font-medium text-foreground hover:bg-sidebar-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
			onClick={onClick}
		>
			重试
		</button>
	);
}
