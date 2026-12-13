import { ChevronDown, FolderOpen, FolderPlus } from "lucide-react";
import { useEffect, useState } from "react";
import { useSessionWorkspace } from "../../workspace/model/use-session-workspace";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";

/**
 * The last segment of a path.
 *
 * Sessions record the directory they ran in, which on Windows is a full path.
 * The label shows the folder name and keeps the whole path in the tooltip,
 * because the folder name alone is not always enough to recognise a project.
 */
export function workspaceName(cwd: string | null): string {
	if (!cwd) return "未选择工作区";
	const trimmed = cwd.replace(/[\\/]+$/, "");
	const segment = trimmed.split(/[\\/]/).pop();
	return segment && segment.length > 0 ? segment : cwd;
}

interface WorkspaceSelectorProps {
	/** Working directory of the open conversation, when it has one. */
	cwd: string | null;
	/** Shows a workspace. The caller also switches to the workspace view. */
	onOpenWorkspace: (id: string) => void;
}

/**
 * Header workspace selector (design doc §4.2).
 *
 * It answers "which folder am I in" with the folder the conversation actually
 * runs in, and offers the other open folders. Choosing one opens it — the
 * conversation's own directory is the runtime's to decide, so this never
 * pretends to move a session into another folder.
 */
export function WorkspaceSelector({ cwd, onOpenWorkspace }: WorkspaceSelectorProps) {
	const workspaces = useWorkspaceStore((state) => state.workspaces);
	const error = useWorkspaceStore((state) => state.error);
	const load = useWorkspaceStore((state) => state.load);
	const addPicked = useWorkspaceStore((state) => state.addPicked);
	const { workspace } = useSessionWorkspace(cwd);
	const [open, setOpen] = useState(false);

	useEffect(() => {
		void load();
	}, [load]);

	useEffect(() => {
		if (!open) return;
		const onKey = (event: KeyboardEvent): void => {
			if (event.key === "Escape") setOpen(false);
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [open]);

	const label = workspace?.name ?? workspaceName(cwd);
	const outside = cwd !== null && workspace === null;

	return (
		<div className="workbench-folder relative">
			<button
				type="button"
				aria-expanded={open}
				aria-label={label}
				title={cwd ?? workspace?.name ?? "这个对话还没有工作目录"}
				className="minds-pressable flex w-full min-w-0 items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
				onClick={() => setOpen((value) => !value)}
			>
				<FolderOpen className="shrink-0" size={14} strokeWidth={1.5} aria-hidden="true" />
				<span className="max-w-[180px] truncate">{label}</span>
				<ChevronDown className="shrink-0" size={12} strokeWidth={1.5} aria-hidden="true" />
			</button>

			{open && (
				<>
					<div className="fixed inset-0 z-40" aria-hidden="true" onClick={() => setOpen(false)} />
					<div
						role="dialog"
						aria-label="选择工作区"
						className="minds-popover-in glass-modal absolute top-full left-0 z-50 mt-1 w-72 rounded-xl border border-border p-2"
					>
						{outside && (
							<p className="px-1 py-1 text-2xs text-muted-foreground">
								这个对话的目录不在已打开的工作区里。
							</p>
						)}

						{workspaces.length === 0 ? (
							<p className="px-1 py-2 text-2xs text-muted-foreground">还没有打开工作区。</p>
						) : (
							<ul className="max-h-56 overflow-y-auto">
								{workspaces.map((entry) => (
									<li key={entry.id}>
										<button
											type="button"
											className="minds-menu-item flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-2xs hover:bg-accent"
											onClick={() => {
												setOpen(false);
												onOpenWorkspace(entry.id);
											}}
										>
											<span className="min-w-0 flex-1 truncate">{entry.name}</span>
											{entry.id === workspace?.id && (
												<span className="shrink-0 text-muted-foreground">当前对话</span>
											)}
										</button>
									</li>
								))}
							</ul>
						)}

						<button
							type="button"
							className="minds-menu-item mt-1 flex w-full items-center gap-2 rounded-md border-t border-border px-2 pt-2 pb-1 text-left text-2xs hover:bg-accent"
							onClick={() => {
								setOpen(false);
								void addPicked().then((added) => {
									if (added) onOpenWorkspace(added.id);
								});
							}}
						>
							<FolderPlus size={13} strokeWidth={1.5} aria-hidden="true" />
							打开文件夹…
						</button>

						{error && (
							<p role="alert" className="px-1 pt-1 text-2xs text-destructive">
								{error}
							</p>
						)}
					</div>
				</>
			)}
		</div>
	);
}
