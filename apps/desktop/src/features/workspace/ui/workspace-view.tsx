import { useEffect, useState } from "react";
import { isTauriHost, listWorkspaces, type WorkspaceDto } from "../../../bridge";
import { FileTree } from "./file-tree";
import { MonacoViewer } from "./monaco-viewer";
import { TerminalPane } from "./terminal-pane";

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
	const [pane, setPane] = useState<"file" | "terminal">("file");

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
			<div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
				<p className="text-sm">还没有打开工作区。</p>
				<p className="max-w-sm text-2xs leading-relaxed text-muted-foreground">
					Minds 目前没有添加工作区的入口界面；工作区通过系统壳注册后出现在这里。
					文件操作全部限制在工作区目录内。
				</p>
			</div>
		);
	}

	const active = workspaceId(activeId, workspaces);

	return (
		<div className="flex min-h-0 flex-1">
			<aside className="flex w-64 shrink-0 flex-col border-r border-border">
				<div className="flex h-8 shrink-0 items-center border-b border-border px-3">
					<span className="truncate text-2xs font-medium">{active?.name ?? "工作区"}</span>
				</div>
				<div className="min-h-0 flex-1 overflow-y-auto">
					{active && (
						<FileTree
							workspaceId={active.id}
							selectedPath={openFile}
							onOpenFile={(path) => setOpenFile(path)}
						/>
					)}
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
				</div>
				{pane === "terminal" ? (
					<TerminalPane cwd={null} />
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
