import { useEffect, useState } from "react";
import type { GitFileChange, RepositoryState } from "../../../bridge";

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
}

type Phase =
	| { state: "loading" }
	| { state: "not-a-repository" }
	| { state: "ready"; repository: RepositoryState }
	| { state: "failed"; message: string };

/**
 * Read-only repository view: branch, ahead/behind, and the changed files.
 *
 * Nothing here mutates the repository. A workbench that stages or commits on
 * the user's behalf needs a review flow first, and showing state is useful on
 * its own.
 */
export function GitPanel({ workspaceId, load, onOpenFile }: GitPanelProps) {
	const [phase, setPhase] = useState<Phase>({ state: "loading" });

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

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex items-center gap-2 border-b border-border px-3 py-2">
				<span className="truncate text-2xs font-medium">{branchSummary(repository)}</span>
				{repository.stashCount > 0 && (
					<span className="shrink-0 text-2xs text-muted-foreground">
						stash {repository.stashCount}
					</span>
				)}
			</div>
			{repository.changes.length === 0 ? (
				<p className="px-3 py-4 text-center text-2xs text-muted-foreground">工作区干净。</p>
			) : (
				<div className="min-h-0 flex-1 overflow-y-auto py-1">
					<ChangeGroup title="已暂存" changes={staged} onOpenFile={onOpenFile} />
					<ChangeGroup title="未暂存" changes={unstaged} onOpenFile={onOpenFile} />
				</div>
			)}
		</div>
	);
}

function ChangeGroup({
	title,
	changes,
	onOpenFile,
}: {
	title: string;
	changes: GitFileChange[];
	onOpenFile?: (path: string) => void;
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
						<button
							type="button"
							className="flex w-full items-center gap-2 px-3 py-1 text-left hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
							onClick={() => onOpenFile?.(change.path)}
						>
							<span className="min-w-0 flex-1 truncate font-mono text-2xs">
								{change.originalPath ? `${change.originalPath} → ${change.path}` : change.path}
							</span>
							<span className="shrink-0 text-2xs text-muted-foreground">{changeLabel(change)}</span>
						</button>
					</li>
				))}
			</ul>
		</section>
	);
}
