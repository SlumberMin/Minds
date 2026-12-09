import { useCallback, useEffect, useMemo, useState } from "react";
import {
	gitBranches,
	gitCommit,
	gitDiscard,
	gitStage,
	gitSwitchBranch,
	gitUnstage,
	isTauriHost,
	type WorkspaceDto,
} from "../../../bridge";
import { useGitStatusStore } from "../model/git-status-store";
import { useOpenTargetStore } from "../model/open-target-store";
import { ChecksPanel } from "./checks-panel";
import { FileTree } from "./file-tree";
import { changeLabel, GitPanel } from "./git-panel";

interface WorkspaceSidebarProps {
	workspace: WorkspaceDto;
	selectedPath: string | null;
	onOpenFile: (path: string) => void;
	onPickFolder: () => void;
}

/**
 * The left column of the workspace: the folder's files, or what changed in it.
 *
 * Both readings of the same folder share one git status, so the tree's markers
 * and the Git tab's list can never disagree about a file.
 */
export function WorkspaceSidebar({
	workspace,
	selectedPath,
	onOpenFile,
	onPickFolder,
}: WorkspaceSidebarProps) {
	const [tab, setTab] = useState<"files" | "git" | "checks">("files");
	// A task card's 「运行检查」 lands on the checks tab of the same workspace.
	const requested = useOpenTargetStore((state) => state.target);
	useEffect(() => {
		if (requested?.kind === "checks" && requested.workspaceId === workspace.id) setTab("checks");
	}, [requested, workspace.id]);
	const load = useGitStatusStore((state) => state.load);
	const changes = useGitStatusStore((state) => state.repository?.changes ?? null);

	useEffect(() => {
		// The tree marks changed rows even while the Git tab is closed, so the
		// status is read as soon as a folder is shown. A folder that is not a
		// repository answers `null`, which is not an error.
		void load(workspace.id).catch(() => undefined);
	}, [load, workspace.id]);

	const listBranches = useCallback(() => gitBranches(workspace.id), [workspace.id]);
	const changeLabels = useMemo(() => {
		const labels = new Map<string, string>();
		for (const change of changes ?? []) labels.set(change.path, changeLabel(change));
		return labels;
	}, [changes]);

	return (
		<aside className="flex w-[260px] shrink-0 flex-col border-r border-border">
			<div className="flex h-8 shrink-0 items-center gap-2 border-b border-border px-3">
				<span className="min-w-0 flex-1 truncate text-2xs font-medium" title={workspace.name}>
					{workspace.name}
				</span>
				<button
					type="button"
					title="打开另一个文件夹"
					className="minds-pressable shrink-0 rounded-md px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={onPickFolder}
				>
					打开…
				</button>
			</div>

			<div className="flex h-7 shrink-0 items-center gap-1 border-b border-border px-2">
				<Tab active={tab === "files"} label="文件" onClick={() => setTab("files")} />
				<Tab
					active={tab === "git"}
					label="Git"
					badge={changes && changes.length > 0 ? changes.length : null}
					onClick={() => setTab("git")}
				/>
				<Tab active={tab === "checks"} label="检查" onClick={() => setTab("checks")} />
			</div>

			<div className="min-h-0 flex-1 overflow-y-auto">
				{tab === "checks" ? (
					<ChecksPanel workspaceId={workspace.id} />
				) : tab === "git" ? (
					<GitPanel
						workspaceId={workspace.id}
						load={load}
						onOpenFile={onOpenFile}
						onStage={isTauriHost ? (paths) => gitStage(workspace.id, paths) : undefined}
						onUnstage={isTauriHost ? (paths) => gitUnstage(workspace.id, paths) : undefined}
						onCommit={isTauriHost ? (message) => gitCommit(workspace.id, message) : undefined}
						onDiscard={isTauriHost ? (paths) => gitDiscard(workspace.id, paths) : undefined}
						listBranches={isTauriHost ? listBranches : undefined}
						onSwitchBranch={
							isTauriHost ? (branch) => gitSwitchBranch(workspace.id, branch) : undefined
						}
					/>
				) : (
					<FileTree
						workspaceId={workspace.id}
						selectedPath={selectedPath}
						onOpenFile={onOpenFile}
						changeLabels={changeLabels}
					/>
				)}
			</div>
		</aside>
	);
}

function Tab({
	active,
	label,
	badge,
	onClick,
}: {
	active: boolean;
	label: string;
	badge?: number | null;
	onClick: () => void;
}) {
	return (
		<button
			type="button"
			aria-pressed={active}
			className={
				active
					? "minds-pressable rounded-md bg-accent px-2 py-0.5 text-2xs"
					: "minds-pressable rounded-md px-2 py-0.5 text-2xs text-muted-foreground hover:bg-accent"
			}
			onClick={onClick}
		>
			{label}
			{badge !== null && badge !== undefined && (
				<span className="ml-1 font-mono text-2xs text-muted-foreground">{badge}</span>
			)}
		</button>
	);
}
