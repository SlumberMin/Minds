import { useEffect, useMemo } from "react";
import type { SessionSummaryDto } from "../../../bridge";
import { onSessionsChanged } from "../../../bridge/session-events";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { groupSessions } from "../model/session-groups";
import { useSessionListStore } from "../model/session-list-store";
import { SessionRow } from "./session-row";

interface SessionListProps {
	/** Session currently open, highlighted in the list. */
	activeId: string | null;
	/** Receives the whole row: the runtime needs the session's cwd to find it. */
	onOpen: (session: SessionSummaryDto) => void;
	/** Opens the branch structure of a session that is not the open one. */
	onShowBranches: (session: SessionSummaryDto) => void;
}

/** The open session's real phase, as a label. `null` for every other row. */
function liveLabelOf(phase: string, isActive: boolean): string | null {
	if (!isActive) return null;
	if (phase === "streaming") return "运行中";
	if (phase === "awaiting-input") return "等待你处理";
	return null;
}

/**
 * List of sessions the runtime has on disk, grouped by day.
 *
 * Rows can be deleted (with confirmation): the shell removes the session
 * directory and re-reads the index. A session with unreadable lines is shown
 * as degraded rather than hidden, so a corrupt file is visible instead of
 * silently absent.
 */
export function SessionList({ activeId, onOpen, onShowBranches }: SessionListProps) {
	const phase = useSessionListStore((state) => state.phase);
	const sessions = useSessionListStore((state) => state.sessions);
	const error = useSessionListStore((state) => state.error);
	const load = useSessionListStore((state) => state.load);
	const activeSessionId = useConversationStore((state) => state.sessionId);
	const conversationPhase = useConversationStore((state) => state.phase);

	// Reload when the open session changes: a brand-new session only appears in
	// the index after its first turn writes the file, and switching sessions is
	// exactly when the user looks here. The scan is incremental (unchanged files
	// are not re-read), so the extra refresh is cheap.
	// biome-ignore lint/correctness/useExhaustiveDependencies: the id changing is the trigger — the effect deliberately does not read its value
	useEffect(() => {
		void load();
	}, [load, activeSessionId]);

	// The runtime writes the session files, so the list cannot know about a new
	// conversation by itself. The shell watches the directory and says
	// "something changed"; the index decides what that means.
	useEffect(() => {
		let unlisten: (() => void) | null = null;
		let disposed = false;
		void onSessionsChanged(() => {
			void load();
		}).then((stop) => {
			if (disposed) {
				stop?.();
				return;
			}
			unlisten = stop;
		});
		return () => {
			disposed = true;
			unlisten?.();
		};
	}, [load]);

	// The buckets are calendar days, so they are recomputed when the list
	// changes rather than on a timer: a session does not move buckets while the
	// window is open, and a wrong bucket is worse than a slightly stale one.
	const groups = useMemo(() => groupSessions(sessions), [sessions]);

	if (phase === "loading" || phase === "idle") {
		return (
			<div className="px-3 py-2" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取对话记录…</span>
				<SkeletonRows />
			</div>
		);
	}

	if (phase === "error") {
		return (
			<div className="px-3 py-2">
				<p role="alert" className="text-2xs text-destructive">
					对话记录读取失败：{error}
				</p>
				<button
					type="button"
					className="minds-pressable mt-2 rounded-full border border-border px-3 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={() => void load()}
				>
					重试
				</button>
			</div>
		);
	}

	if (sessions.length === 0) {
		return (
			<div className="px-3 py-2">
				<p className="text-2xs text-muted-foreground">还没有对话。发出第一条消息后会出现在这里。</p>
			</div>
		);
	}

	return (
		<div className="flex flex-col gap-2">
			{groups.map((group) => (
				<section key={group.bucket} aria-label={group.label}>
					<h3 className="sticky top-0 z-10 flex items-center gap-2 bg-sidebar/90 px-3 pt-2 pb-1 text-2xs font-semibold tracking-wide text-muted-foreground backdrop-blur-sm">
						<span>{group.label}</span>
						<span className="font-normal tabular-nums opacity-70">{group.sessions.length}</span>
					</h3>
					<ul className="minds-stagger flex flex-col gap-0.5 px-2">
						{group.sessions.map((session, index) => (
							<SessionRow
								key={session.id}
								session={session}
								active={session.id === activeId}
								liveLabel={liveLabelOf(conversationPhase, session.id === activeId)}
								staggerIndex={index}
								onOpen={() => onOpen(session)}
								onRenamed={() => void load()}
								onShowBranches={() => onShowBranches(session)}
								onDeleted={() => void load()}
							/>
						))}
					</ul>
				</section>
			))}
		</div>
	);
}

/**
 * Placeholder rows while the index is being read.
 *
 * A shimmer over the shape of the list is more informative than a spinner:
 * it shows how many rows to expect and where they will land.
 */
function SkeletonRows() {
	return (
		<ul className="mt-2 flex flex-col gap-1.5" aria-hidden="true">
			{[0, 1, 2].map((row) => (
				<li key={row} className="flex flex-col gap-1">
					<span className="minds-skeleton h-2.5 w-3/4 rounded" />
					<span className="minds-skeleton h-2 w-1/2 rounded" />
				</li>
			))}
		</ul>
	);
}
