import { useEffect, useState } from "react";
import {
	addWorkspace,
	gitCommit,
	gitStage,
	gitStatus,
	gitUnstage,
	isTauriHost,
	listWorkspaces,
	type WorkspaceDto,
} from "../../../bridge";
import { DiffView } from "./diff-view";
import { FileTree } from "./file-tree";
import { GitPanel } from "./git-panel";
import { MonacoViewer } from "./monaco-viewer";
import { TerminalPane } from "./terminal-pane";

/** Whether the folder picker can work here (only the desktop shell has one). */
const canPickFolder = isTauriHost;

/**
 * Ask for a directory and register it.
 *
 * The dialog returns an absolute path; it goes straight to the shell, which
 * stores it. The renderer keeps only the id it gets back.
 */
async function pickFolder(): Promise<WorkspaceDto | null> {
	const { open } = await import("@tauri-apps/plugin-dialog");
	const selected = await open({ directory: true, multiple: false });
	if (typeof selected !== "string") return null;
	return addWorkspace(selected);
}

/**
 * Workspace view: a tree on the left, the selected file on the right.
 *
 * The workspace list is read from the shell's registry; when it is empty the
 * view says how to add one instead of showing a blank pane.
 */
export function WorkspaceView() {
	const [workspaces, setWorkspaces] = useState<WorkspaceDto[]>([]);
	const [activeId, setActiveId] = useState<string | null>(null);
	const [openFile, setOpenFile] = useState<string | null>(null);
	const [error, setError] = useState<string | null>(null);
	// The right pane shows either a file or a shell; a shell needs a pty, which
	// only the desktop shell has.
	const [pane, setPane] = useState<"file" | "diff" | "terminal">("file");
	/** Left sidebar: the file tree or the repository view. */
	const [sidebar, setSidebar] = useState<"files" | "git">("files");

	/** Register a directory and show it; a dismissed dialog changes nothing. */
	const openFolder = async (): Promise<void> => {
		try {
			const added = await pickFolder();
			if (!added) return;
			// `addWorkspace` is idempotent for the same directory, so a second
			// pick must not duplicate the row.
			setWorkspaces((current) =>
				current.some((workspace) => workspace.id === added.id) ? current : [...current, added],
			);
			setActiveId(added.id);
			setOpenFile(null);
			setError(null);
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
		}
	};

	useEffect(() => {
		let cancelled = false;
		void (async () => {
			try {
				// The browser preview has no shell to ask; an empty list is correct
				// there rather than an error about a missing IPC bridge.
				const listed = isTauriHost ? await listWorkspaces() : [];
				if (cancelled) return;
				setWorkspaces(listed);
				setActiveId(listed[0]?.id ?? null);
			} catch (failure) {
				if (!cancelled) {
					setError(failure instanceof Error ? failure.message : String(failure));
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, []);

	if (error) {
		return (
			<div className="flex flex-1 items-center justify-center">
				<p role="alert" className="text-sm text-destructive">
					{error}
				</p>
			</div>
		);
	}

	if (workspaces.length === 0) {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-3 px-6 text-center">
				<p className="text-sm">还没有打开工作区。</p>
				<p className="max-w-sm text-2xs leading-relaxed text-muted-foreground">
					选择一个目录开始。文件操作全部限制在该目录内，Minds 不会读取其外的路径。
				</p>
				<button
					type="button"
					disabled={!canPickFolder}
					title={canPickFolder ? undefined : "浏览器预览没有文件对话框"}
					className="rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
					onClick={() => void openFolder()}
				>
					打开文件夹…
				</button>
			</div>
		);
	}

	const active = workspaceId(activeId, workspaces);

	return (
		<div className="flex min-h-0 flex-1">
			<aside className="flex w-52 shrink-0 flex-col border-r border-border xl:w-64">
				<div className="flex h-8 shrink-0 items-center gap-2 border-b border-border px-3">
					<span className="min-w-0 flex-1 truncate text-2xs font-medium">
						{active?.name ?? "工作区"}
					</span>
					<button
						type="button"
						title="打开另一个文件夹"
						className="shrink-0 rounded-md px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
						onClick={() => void openFolder()}
					>
						打开…
					</button>
				</div>
				<div className="flex h-7 shrink-0 items-center gap-1 border-b border-border px-2">
					{/* Two ways to look at the same folder: its files, or what changed. */}
					<button
						type="button"
						aria-pressed={sidebar === "files"}
						className={
							sidebar === "files"
								? "rounded-md bg-accent px-2 py-0.5 text-2xs"
								: "rounded-md px-2 py-0.5 text-2xs text-muted-foreground hover:bg-accent"
						}
						onClick={() => setSidebar("files")}
					>
						文件
					</button>
					<button
						type="button"
						aria-pressed={sidebar === "git"}
						className={
							sidebar === "git"
								? "rounded-md bg-accent px-2 py-0.5 text-2xs"
								: "rounded-md px-2 py-0.5 text-2xs text-muted-foreground hover:bg-accent"
						}
						onClick={() => setSidebar("git")}
					>
						Git
					</button>
				</div>
				<div className="min-h-0 flex-1 overflow-y-auto">
					{active &&
						(sidebar === "git" ? (
							<GitPanel
								workspaceId={active.id}
								load={gitStatus}
								onOpenFile={(path) => {
									setOpenFile(path);
								}}
								onStage={isTauriHost ? (paths) => gitStage(active.id, paths) : undefined}
								onUnstage={isTauriHost ? (paths) => gitUnstage(active.id, paths) : undefined}
								onCommit={isTauriHost ? (message) => gitCommit(active.id, message) : undefined}
							/>
						) : (
							<FileTree
								workspaceId={active.id}
								selectedPath={openFile}
								onOpenFile={(path) => setOpenFile(path)}
							/>
						))}
				</div>
			</aside>
			<main className="flex min-h-0 min-w-0 flex-1 flex-col">
				<div className="flex h-8 shrink-0 items-center gap-1 border-b border-border px-2">
					<button
						type="button"
						aria-pressed={pane === "file"}
						className={
							pane === "file"
								? "rounded-md bg-accent px-2 py-0.5 text-2xs"
								: "rounded-md px-2 py-0.5 text-2xs text-muted-foreground hover:bg-accent"
						}
						onClick={() => setPane("file")}
					>
						文件
					</button>
					<button
						type="button"
						aria-pressed={pane === "terminal"}
						disabled={!isTauriHost}
						title={isTauriHost ? undefined : "浏览器预览没有终端"}
						className={
							pane === "terminal"
								? "rounded-md bg-accent px-2 py-0.5 text-2xs"
								: "rounded-md px-2 py-0.5 text-2xs text-muted-foreground hover:bg-accent disabled:opacity-40"
						}
						onClick={() => setPane("terminal")}
					>
						终端
					</button>
					<button
						type="button"
						aria-pressed={pane === "diff"}
						disabled={!openFile}
						title={openFile ? "查看这个文件的改动" : "先选择一个文件"}
						className={
							pane === "diff"
								? "rounded-md bg-accent px-2 py-0.5 text-2xs"
								: "rounded-md px-2 py-0.5 text-2xs text-muted-foreground hover:bg-accent disabled:opacity-40"
						}
						onClick={() => setPane("diff")}
					>
						差异
					</button>
				</div>
				{pane === "terminal" ? (
					<TerminalPane workspaceId={active?.id ?? null} />
				) : pane === "diff" && active && openFile ? (
					<DiffView workspaceId={active.id} path={openFile} />
				) : active ? (
					<MonacoViewer workspaceId={active.id} path={openFile} />
				) : (
					<p className="m-auto text-2xs text-muted-foreground">选择一个工作区。</p>
				)}
			</main>
		</div>
	);
}

function workspaceId(id: string | null, workspaces: WorkspaceDto[]): WorkspaceDto | null {
	if (id === null) return null;
	return workspaces.find((workspace) => workspace.id === id) ?? null;
}
