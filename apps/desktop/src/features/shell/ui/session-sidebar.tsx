/**
 * The session sidebar.
 *
 * Two ways to read it: the list of sessions on disk, or the branch structure of
 * the session that is open. Both are read-only views over files the runtime
 * owns — Minds never edits them behind the runtime's back.
 *
 * The width is the user's (design doc §4.4), and the column can be collapsed
 * entirely to give the transcript the whole window.
 */
import { cn } from "@minds/ui";
import { GitBranch, ListTree } from "lucide-react";
import { useRef } from "react";
import type { SessionSummaryDto } from "../../../bridge";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { useSessionListStore } from "../../sessions/model/session-list-store";
import { BranchTreeView } from "../../sessions/ui/branch-tree-view";
import { OpenSessions } from "../../sessions/ui/open-sessions";
import { SessionList } from "../../sessions/ui/session-list";

export type SidebarMode = "list" | "branches";

export interface SessionSidebarProps {
	mode: SidebarMode;
	onModeChange: (mode: SidebarMode) => void;
	/** The runtime the opened session belongs to. */
	runtimeId: string | null;
	/** Opens the context panel on the usage view. */
	onShowUsage: () => void;
}

export function SessionSidebar({
	mode,
	onModeChange,
	runtimeId,
	onShowUsage,
}: SessionSidebarProps) {
	const sessionId = useConversationStore((state) => state.sessionId);
	const switchTo = useConversationStore((state) => state.switchTo);
	const refreshHistory = useConversationStore((state) => state.refreshHistory);
	const fork = useRef<typeof refreshHistory | null>(null);

	/** The runtime needs the session's own working directory to find it. */
	const openSession = (session: SessionSummaryDto): void => {
		void switchTo(
			{ sessionId: session.id, cwd: session.cwd.trim() ? session.cwd : null, title: session.title },
			runtimeId ?? "omp",
		);
	};

	/**
	 * The branch tree only exists for the session that is open, so asking for
	 * another session's branches means opening it first. The mode switches in
	 * the same click so the user lands on the tree rather than the transcript.
	 */
	const showBranches = (session: SessionSummaryDto): void => {
		openSession(session);
		onModeChange("branches");
	};

	return (
		<aside className="relative flex h-full min-h-0 flex-col" aria-label="对话侧栏">
			<div className="flex shrink-0 items-center gap-1 px-3 pt-2 pb-1.5">
				<SidebarTab
					active={mode === "list"}
					icon={<ListTree size={14} strokeWidth={1.5} aria-hidden="true" />}
					label="对话记录"
					onClick={() => onModeChange("list")}
				/>
				<SidebarTab
					active={mode === "branches"}
					icon={<GitBranch size={14} strokeWidth={1.5} aria-hidden="true" />}
					label="分支"
					disabled={!sessionId}
					title={sessionId ? "查看当前对话的分支" : "先打开一个对话"}
					onClick={() => onModeChange("branches")}
				/>
			</div>

			{mode === "list" && <OpenSessions />}
			{mode === "list" ? (
				<SessionList activeId={sessionId} onOpen={openSession} onShowBranches={showBranches} />
			) : sessionId ? (
				<div className="flex min-h-0 flex-1 flex-col">
					<BranchTreeView
						key={sessionId}
						sessionId={sessionId}
						onForked={() => {
							// Forking writes a separate session. Its parent stays on the same leaf.
							fork.current = refreshHistory;
						}}
						onChanged={() => {
							void useSessionListStore.getState().load();
							if (fork.current === refreshHistory) {
								fork.current = null;
								return;
							}
							return refreshHistory();
						}}
					/>
				</div>
			) : (
				<p className="minds-enter px-3 py-4 text-2xs leading-relaxed text-muted-foreground">
					先打开一个对话，再查看它的分支。
				</p>
			)}

			<div className="shrink-0 p-2">
				<button
					type="button"
					className="minds-pressable w-full rounded-lg px-2.5 py-1.5 text-left text-2xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={onShowUsage}
				>
					查看本对话的用量
				</button>
			</div>
		</aside>
	);
}

function SidebarTab({
	active,
	icon,
	label,
	disabled,
	title,
	onClick,
}: {
	active: boolean;
	icon: React.ReactNode;
	label: string;
	disabled?: boolean;
	title?: string;
	onClick: () => void;
}) {
	return (
		<button
			type="button"
			aria-pressed={active}
			disabled={disabled}
			title={title}
			className={cn(
				"minds-pressable inline-flex h-7 items-center gap-1.5 rounded-md px-2 text-xs focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
				active
					? "bg-sidebar-accent font-medium text-foreground"
					: "text-muted-foreground hover:bg-accent hover:text-foreground",
				disabled && "pointer-events-none opacity-40",
			)}
			onClick={onClick}
		>
			{icon}
			{label}
		</button>
	);
}
