import { type CSSProperties, useEffect } from "react";
import type { SessionSummaryDto } from "../../../bridge";
import { onSessionsChanged } from "../../../bridge/session-events";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { cwdLabel, formatSessionTime, useSessionListStore } from "../model/session-list-store";

interface SessionListProps {
	/** Session currently open, highlighted in the list. */
	activeId: string | null;
	/** Receives the whole row: the runtime needs the session's cwd to find it. */
	onOpen: (session: SessionSummaryDto) => void;
}

/**
 * Read-only list of sessions the runtime has on disk.
 *
 * Rows are not editable and not deletable: the index is a viewer over files
 * Minds does not own. A session with unreadable lines is shown as degraded
 * rather than hidden, so a corrupt file is visible instead of silently absent.
 */
export function SessionList({ activeId, onOpen }: SessionListProps) {
	const phase = useSessionListStore((state) => state.phase);
	const sessions = useSessionListStore((state) => state.sessions);
	const error = useSessionListStore((state) => state.error);
	const load = useSessionListStore((state) => state.load);
	const activeSessionId = useConversationStore((state) => state.sessionId);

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
					className="mt-1.5 rounded-md border border-border px-2 py-1 text-2xs hover:bg-accent"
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
		<ul className="minds-stagger flex flex-col gap-0.5 px-2" aria-label="会话列表">
			{sessions.map((session, index) => {
				const active = session.id === activeId;
				return (
					<li
						key={session.id}
						className="minds-enter"
						style={{ "--stagger-index": index } as CSSProperties}
					>
						<button
							type="button"
							aria-current={active ? "true" : undefined}
							className={
								active
									? "minds-pressable w-full rounded-md border border-border bg-accent px-2 py-1.5 text-left"
									: "minds-pressable w-full rounded-md px-2 py-1.5 text-left hover:bg-accent"
							}
							onClick={() => onOpen(session)}
						>
							<span className="flex items-baseline gap-1.5">
								<span className="truncate text-xs">{session.title}</span>
								{session.degraded && (
									<span
										className="shrink-0 text-2xs text-destructive"
										title={`${session.malformedLines} 行无法解析`}
									>
										损坏
									</span>
								)}
							</span>
							<span className="mt-0.5 flex items-center gap-1.5 text-2xs text-muted-foreground">
								<span className="truncate font-mono">{cwdLabel(session.cwd)}</span>
								<span aria-hidden="true">·</span>
								<span className="shrink-0">{formatSessionTime(session.timestamp)}</span>
							</span>
						</button>
					</li>
				);
			})}
		</ul>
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
