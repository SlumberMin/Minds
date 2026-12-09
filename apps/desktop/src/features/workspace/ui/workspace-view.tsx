import { Button } from "@minds/ui";
import { useEffect, useState } from "react";
import { isTauriHost } from "../../../bridge";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { ConversationView } from "../../conversation/ui/conversation-view";
import { useOpenTargetStore } from "../model/open-target-store";
import { useSessionWorkspace } from "../model/use-session-workspace";
import { useWorkspaceStore } from "../model/workspace-store";
import { type ArtifactKind, ArtifactPane } from "./artifact-pane";
import { WorkspaceSidebar } from "./workspace-sidebar";

/** The file in view, remembered with the folder it belongs to. */
interface OpenFile {
	workspaceId: string;
	path: string;
}

/**
 * Workspace view: the folder on the left, the conversation above the artefacts.
 *
 * The conversation is not a second project: the session's own `cwd` decides
 * which folder opens here, and a path clicked in a tool call opens in the pane
 * below rather than replacing the transcript. The middle column is read-only —
 * the composer belongs to the conversation view, so a draft is never split
 * between two inputs.
 */
export function WorkspaceView() {
	const workspaces = useWorkspaceStore((state) => state.workspaces);
	const activeId = useWorkspaceStore((state) => state.activeId);
	const error = useWorkspaceStore((state) => state.error);
	const load = useWorkspaceStore((state) => state.load);
	const addPicked = useWorkspaceStore((state) => state.addPicked);
	const setActive = useWorkspaceStore((state) => state.setActive);
	const applyDefault = useWorkspaceStore((state) => state.applyDefault);
	const cwd = useConversationStore((state) => state.cwd);
	const openTarget = useOpenTargetStore((state) => state.open);
	const target = useOpenTargetStore((state) => state.target);
	const targetError = useOpenTargetStore((state) => state.error);
	const clearTarget = useOpenTargetStore((state) => state.clear);
	const { workspace: sessionWorkspace } = useSessionWorkspace(cwd);

	const [open, setOpen] = useState<OpenFile | null>(null);
	const [kind, setKind] = useState<ArtifactKind>("file");

	useEffect(() => {
		void load();
	}, [load]);

	useEffect(() => {
		// The conversation's own folder wins; when it runs outside every open
		// folder, the remembered default does.
		applyDefault(sessionWorkspace?.id ?? null);
	}, [sessionWorkspace, applyDefault]);

	// A path clicked in a tool call opens here, in the pane below the transcript.
	useEffect(() => {
		if (!target) return;
		setActive(target.workspaceId);
		setOpen({ workspaceId: target.workspaceId, path: target.path });
		if (target.kind !== "checks") setKind(target.kind === "diff" ? "diff" : "file");
	}, [target, setActive]);

	const active = workspaces.find((workspace) => workspace.id === activeId) ?? null;
	const path = open && active && open.workspaceId === active.id ? open.path : null;

	if (error) {
		return (
			<div className="flex flex-1 items-center justify-center px-6">
				<p role="alert" className="text-sm text-destructive">
					{error}
				</p>
			</div>
		);
	}

	if (!active) {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-3 px-6 text-center">
				<p className="text-sm">还没有打开工作区。</p>
				<p className="max-w-sm text-2xs leading-relaxed text-muted-foreground">
					选择一个目录开始。文件操作全部限制在该目录内，Minds 不会读取其外的路径。
				</p>
				<Button
					variant="primary"
					size="sm"
					disabled={!isTauriHost}
					title={isTauriHost ? undefined : "浏览器预览没有文件对话框"}
					onClick={() => void addPicked()}
				>
					打开文件夹…
				</Button>
			</div>
		);
	}

	return (
		<div className="flex min-h-0 flex-1">
			<WorkspaceSidebar
				workspace={active}
				selectedPath={path}
				onOpenFile={(next) => setOpen({ workspaceId: active.id, path: next })}
				onPickFolder={() => void addPicked()}
			/>

			<div className="flex min-h-0 min-w-0 flex-1 flex-col">
				{targetError && (
					<p
						role="alert"
						className="flex shrink-0 items-center gap-2 border-b border-border px-3 py-1.5 text-2xs"
					>
						<span className="min-w-0 flex-1">{targetError}</span>
						<button
							type="button"
							className="minds-pressable shrink-0 rounded-md border border-border px-1.5 py-0.5 hover:bg-accent"
							onClick={clearTarget}
						>
							知道了
						</button>
					</p>
				)}

				<main className="flex min-h-0 flex-1 flex-col px-4 py-3">
					<div className="mx-auto flex min-h-0 w-full max-w-[760px] flex-1 flex-col">
						<ConversationView
							readOnly
							onOpenPath={(next, nextKind) => void openTarget(next, nextKind)}
						/>
					</div>
				</main>

				<ArtifactPane workspaceId={active.id} path={path} kind={kind} onKindChange={setKind} />
			</div>
		</div>
	);
}
