import { Button } from "@minds/ui";
import { useEffect, useState } from "react";
import type { GitFileChange, RepositoryState } from "../../../bridge";
import { BranchSwitcher } from "./branch-switcher";

/** The two letters a file's state reads as, in one place. */
export function changeLabel(change: GitFileChange): string {
	if (change.untracked) return "未跟踪";
	if (change.staged && change.worktree !== ".") return "已暂存 · 有改动";
	if (change.staged) return "已暂存";
	switch (change.worktree) {
		case "M":
			return "已修改";
		case "D":
			return "已删除";
		case "A":
			return "已新增";
		case "R":
			return "已重命名";
		case "C":
			return "已复制";
		default:
			return "有改动";
	}
}

/**
 * Grouping for the list: staged changes first, then everything else.
 *
 * Git's own vocabulary, because that is what the user will see in a terminal
 * and in their editor; inventing synonyms here would make the two disagree.
 */
export function groupChanges(changes: GitFileChange[]): {
	staged: GitFileChange[];
	unstaged: GitFileChange[];
} {
	return {
		staged: changes.filter((change) => change.staged || change.index === "A"),
		unstaged: changes.filter((change) => !change.staged && change.index !== "A"),
	};
}

/** "main · ↑3 ↓1" — the one line that answers "where am I". */
export function branchSummary(state: RepositoryState): string {
	if (!state.branch) return state.detached ? "游离 HEAD" : "未知分支";
	// Ahead and behind read as one unit, the way `git status` prints them.
	const tracking: string[] = [];
	if (state.ahead > 0) tracking.push(`↑${state.ahead}`);
	if (state.behind > 0) tracking.push(`↓${state.behind}`);
	return tracking.length > 0 ? `${state.branch} · ${tracking.join(" ")}` : state.branch;
}

interface GitPanelProps {
	workspaceId: string;
	/** Read the state; injected so the panel is not tied to IPC. */
	load: (workspaceId: string) => Promise<RepositoryState | null>;
	/** Called when the user clicks a changed file. */
	onOpenFile?: (path: string) => void;
	/** Stage workspace-relative paths. Absent in previews: no buttons shown. */
	onStage?: (paths: string[]) => Promise<void>;
	/** Unstage workspace-relative paths; the worktree keeps its edits. */
	onUnstage?: (paths: string[]) => Promise<void>;
	/**
	 * Commit the staged changes with the user's message; resolves to a
	 * `"<hash> <subject>"` summary line shown as confirmation.
	 */
	onCommit?: (message: string) => Promise<string>;
	/** Discard unstaged edits; the host snapshots each file first. */
	onDiscard?: (paths: string[]) => Promise<void>;
	listBranches?: () => Promise<string[]>;
	onSwitchBranch?: (branch: string) => Promise<void>;
}

type Phase =
	| { state: "loading" }
	| { state: "not-a-repository" }
	| { state: "ready"; repository: RepositoryState }
	| { state: "failed"; message: string };

/**
 * Repository view: branch, ahead/behind, changed files, and the minimal write
 * path — stage, unstage, commit.
 *
 * Deliberately narrower than a full client: staging is trivially reversible
 * and committing uses the user's own message. Discard is offered only for
 * tracked files, behind a confirmation, and the host snapshots each file into
 * its history first so it can be undone; reset and force-push are not offered.
 */
export function GitPanel({
	workspaceId,
	load,
	onOpenFile,
	onStage,
	onUnstage,
	onCommit,
	onDiscard,
	listBranches,
	onSwitchBranch,
}: GitPanelProps) {
	const [phase, setPhase] = useState<Phase>({ state: "loading" });
	const [message, setMessage] = useState("");
	const [committing, setCommitting] = useState(false);
	const [confirmation, setConfirmation] = useState<string | null>(null);
	const [mutationError, setMutationError] = useState<string | null>(null);

	useEffect(() => {
		let cancelled = false;
		setPhase({ state: "loading" });
		void (async () => {
			try {
				const repository = await load(workspaceId);
				if (cancelled) return;
				setPhase(repository ? { state: "ready", repository } : { state: "not-a-repository" });
			} catch (error) {
				if (!cancelled) {
					setPhase({
						state: "failed",
						message: error instanceof Error ? error.message : String(error),
					});
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, [workspaceId, load]);

	if (phase.state === "loading") {
		return (
			<div className="flex flex-1 items-center justify-center py-6" aria-busy="true">
				<span className="text-2xs text-muted-foreground">正在读取仓库状态…</span>
			</div>
		);
	}

	if (phase.state === "not-a-repository") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1 px-4 py-6 text-center">
				<p className="text-2xs">这个文件夹不是 Git 仓库。</p>
				<p className="text-2xs text-muted-foreground">文件浏览和终端仍然可用。</p>
			</div>
		);
	}

	if (phase.state === "failed") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1 px-4 py-6 text-center">
				<p role="alert" className="text-2xs">
					无法读取仓库状态。
				</p>
				<p className="text-2xs leading-relaxed text-muted-foreground">{phase.message}</p>
			</div>
		);
	}

	const repository = phase.repository;
	const { staged, unstaged } = groupChanges(repository.changes);

	/** Run a mutation, then reload: state comes from git, never from optimism. */
	const mutate = async (action: () => Promise<void>) => {
		setMutationError(null);
		try {
			await action();
		} catch (error) {
			setMutationError(error instanceof Error ? error.message : String(error));
		}
		setPhase({ state: "loading" });
		try {
			const next = await load(workspaceId);
			setPhase(next ? { state: "ready", repository: next } : { state: "not-a-repository" });
		} catch (error) {
			setPhase({
				state: "failed",
				message: error instanceof Error ? error.message : String(error),
			});
		}
	};

	const submitCommit = async () => {
		if (!onCommit || staged.length === 0 || message.trim() === "" || committing) return;
		setCommitting(true);
		setMutationError(null);
		try {
			const summary = await onCommit(message);
			setConfirmation(summary);
			setMessage("");
			setPhase({ state: "loading" });
			const next = await load(workspaceId);
			setPhase(next ? { state: "ready", repository: next } : { state: "not-a-repository" });
		} catch (error) {
			setMutationError(error instanceof Error ? error.message : String(error));
		} finally {
			setCommitting(false);
		}
	};

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex items-center gap-2 border-b border-border px-3 py-2">
				<span className="truncate text-2xs font-medium">{branchSummary(repository)}</span>
				{listBranches && onSwitchBranch && (
					<BranchSwitcher
						current={repository.branch}
						listBranches={listBranches}
						onSwitch={(branch) => mutate(() => onSwitchBranch(branch))}
					/>
				)}
				{repository.stashCount > 0 && (
					<span className="shrink-0 text-2xs text-muted-foreground">
						stash {repository.stashCount}
					</span>
				)}
			</div>
			{mutationError !== null && (
				<p role="alert" className="border-b border-border px-3 py-1.5 text-2xs text-destructive">
					{mutationError}
				</p>
			)}
			{confirmation !== null && (
				<p className="border-b border-border px-3 py-1.5 font-mono text-2xs text-muted-foreground">
					已提交 {confirmation}
				</p>
			)}
			{repository.changes.length === 0 ? (
				<p className="px-3 py-4 text-center text-2xs text-muted-foreground">工作区干净。</p>
			) : (
				<div className="min-h-0 flex-1 overflow-y-auto py-1">
					<ChangeGroup
						title="已暂存"
						changes={staged}
						onOpenFile={onOpenFile}
						rowAction={onUnstage ? (change) => mutate(() => onUnstage([change.path])) : undefined}
						rowActionLabel="取消暂存"
					/>
					<ChangeGroup
						title="未暂存"
						changes={unstaged}
						onOpenFile={onOpenFile}
						rowAction={onStage ? (change) => mutate(() => onStage([change.path])) : undefined}
						rowActionLabel="暂存"
						secondaryAction={
							onDiscard
								? (change) => {
										if (!window.confirm(`放弃「${change.path}」的未暂存改动？可在文件历史里恢复。`))
											return;
										mutate(() => onDiscard([change.path]));
									}
								: undefined
						}
					/>
				</div>
			)}
			{onCommit && staged.length > 0 && (
				<div className="border-t border-border px-3 py-2">
					<textarea
						value={message}
						onChange={(event) => setMessage(event.target.value)}
						placeholder="提交信息（用自己的话，不代写）"
						rows={2}
						aria-label="提交信息"
						className="minds-field w-full resize-none rounded-md border border-border bg-transparent px-2 py-1.5 text-2xs placeholder:text-muted-foreground"
					/>
					<Button
						variant="primary"
						size="sm"
						loading={committing}
						loadingLabel="正在提交"
						disabled={message.trim() === ""}
						onClick={() => void submitCommit()}
						className="mt-1.5 w-full"
					>
						{committing ? "正在提交" : `提交 ${staged.length} 个已暂存变更`}
					</Button>
				</div>
			)}
		</div>
	);
}

function ChangeGroup({
	title,
	changes,
	onOpenFile,
	rowAction,
	rowActionLabel,
	secondaryAction,
}: {
	secondaryAction?: (change: GitFileChange) => void;
	title: string;
	changes: GitFileChange[];
	onOpenFile?: (path: string) => void;
	/** Per-row reversible action (stage / unstage); absent in previews. */
	rowAction?: (change: GitFileChange) => void;
	rowActionLabel?: string;
}) {
	if (changes.length === 0) return null;
	return (
		<section>
			<h2 className="px-3 pt-2 pb-1 text-2xs font-medium tracking-wide text-muted-foreground uppercase">
				{title} · {changes.length}
			</h2>
			<ul>
				{changes.map((change) => (
					<li key={`${change.index}${change.path}`}>
						<div className="flex items-center gap-2 px-3 py-1 hover:bg-accent">
							<button
								type="button"
								disabled={change.outsideWorkspace || !onOpenFile}
								title={
									change.outsideWorkspace
										? "仓库内、当前工作区外的文件，无法从工作区打开"
										: undefined
								}
								className="min-w-0 flex-1 truncate text-left font-mono text-2xs focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:cursor-default disabled:opacity-70"
								onClick={() => onOpenFile?.(change.path)}
							>
								{change.originalPath ? `${change.originalPath} → ${change.path}` : change.path}
							</button>
							{change.outsideWorkspace && (
								<span className="shrink-0 text-2xs text-muted-foreground" title="提交会包含此文件">
									工作区外
								</span>
							)}
							{rowAction && rowActionLabel && (
								<button
									type="button"
									disabled={change.outsideWorkspace}
									title={
										change.outsideWorkspace ? "工作区外的文件请在其他 Git 客户端操作" : undefined
									}
									className="shrink-0 rounded-md border border-border px-1.5 py-0.5 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:cursor-default disabled:opacity-40"
									onClick={() => rowAction(change)}
								>
									{rowActionLabel}
								</button>
							)}
							{secondaryAction && !change.outsideWorkspace && (
								<button
									type="button"
									className="shrink-0 rounded-md border border-destructive px-1.5 py-0.5 text-2xs text-destructive hover:bg-destructive/10 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
									onClick={() => secondaryAction(change)}
								>
									放弃
								</button>
							)}
							<span className="shrink-0 text-2xs text-muted-foreground">{changeLabel(change)}</span>
						</div>
					</li>
				))}
			</ul>
		</section>
	);
}
