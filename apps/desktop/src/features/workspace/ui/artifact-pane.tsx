import { lazy, Suspense, useEffect, useState } from "react";
import { isTauriHost } from "../../../bridge";
import { DiffView } from "./diff-view";
import { TerminalPane } from "./terminal-pane";

/**
 * Monaco and its language workers are most of the workspace bundle (audit
 * §25.8: ~3.2 MB + ~7 MB). They load the first time a file is opened, so the
 * tree, Diff and task results are usable before the editor is.
 */
const MonacoViewer = lazy(async () => {
	const module = await import("./monaco-viewer");
	return { default: module.MonacoViewer };
});

/** Which artefact the pane shows. */
export type ArtifactKind = "file" | "diff" | "terminal";

interface ArtifactPaneProps {
	workspaceId: string;
	/** Workspace-relative path of the file in view; `null` when none is chosen. */
	path: string | null;
	kind: ArtifactKind;
	onKindChange: (kind: ArtifactKind) => void;
}

/**
 * The artefact pane: what the agent produced, beside the conversation.
 *
 * Three readings of one folder — the file itself, what changed in it, and a
 * shell. The terminal is the only one that needs a pty, so in the browser
 * preview it is disabled and says why instead of failing on click.
 */
export function ArtifactPane({ workspaceId, path, kind, onKindChange }: ArtifactPaneProps) {
	const [terminalOpened, setTerminalOpened] = useState(false);
	useEffect(() => {
		if (kind === "terminal") setTerminalOpened(true);
	}, [kind]);
	return (
		<section
			aria-label="产物"
			className="flex h-[44%] min-h-[180px] shrink-0 flex-col border-t border-border"
		>
			<div
				role="toolbar"
				aria-label="产物视图"
				className="flex h-9 shrink-0 items-center gap-0.5 border-b border-border bg-card px-2"
			>
				<PaneTab active={kind === "file"} label="文件" onClick={() => onKindChange("file")} />
				<PaneTab
					active={kind === "diff"}
					label="Diff"
					onClick={() => onKindChange("diff")}
					disabled={path === null}
					disabledReason="先选择一个文件"
				/>
				<PaneTab
					active={kind === "terminal"}
					label="终端"
					onClick={() => onKindChange("terminal")}
					disabled={!isTauriHost}
					disabledReason="浏览器预览没有终端"
				/>
				{path !== null && (
					<span
						title={path}
						className="ml-2 min-w-0 flex-1 truncate text-right font-mono text-2xs text-muted-foreground"
					>
						{path}
					</span>
				)}
			</div>

			{!isTauriHost && (
				<p className="border-b border-border px-2 py-1 text-2xs text-muted-foreground">
					浏览器预览没有终端，文件和 Diff 仍然可用。
				</p>
			)}

			{/* The editor and the terminal stay mounted once opened: switching tabs
			    must not drop an unsaved buffer or kill the shell (handoff §25.1). */}
			<div className={kind === "file" ? "min-h-0 flex-1" : "hidden"}>
				{path === null ? (
					<PaneEmpty title="未打开文件" hint="在左侧文件树或 Git 面板中选择一个文件。" />
				) : (
					<Suspense
						fallback={
							<p className="px-4 py-6 text-2xs text-muted-foreground" aria-busy="true">
								正在加载编辑器…
							</p>
						}
					>
						<MonacoViewer workspaceId={workspaceId} path={path} />
					</Suspense>
				)}
			</div>
			{terminalOpened && isTauriHost && (
				<div className={kind === "terminal" ? "min-h-0 flex-1" : "hidden"}>
					<TerminalPane workspaceId={workspaceId} />
				</div>
			)}
			<div className={kind === "file" ? "hidden" : "min-h-0 flex-1"}>
				{kind === "terminal" ? (
					isTauriHost ? null : (
						<p className="m-auto px-4 py-6 text-center text-2xs text-muted-foreground">
							浏览器预览没有终端。
						</p>
					)
				) : kind === "diff" ? (
					path === null ? (
						<PaneEmpty title="没有可对比的文件" hint="先在左侧选择一个文件。" />
					) : (
						<DiffView workspaceId={workspaceId} path={path} />
					)
				) : null}
			</div>
		</section>
	);
}

function PaneEmpty({ title, hint }: { title: string; hint: string }) {
	return (
		<div className="minds-enter flex h-full flex-col items-center justify-center gap-1 px-4 py-6 text-center">
			<p className="text-2xs font-medium">{title}</p>
			<p className="text-2xs text-muted-foreground">{hint}</p>
		</div>
	);
}

function PaneTab({
	active,
	label,
	onClick,
	disabled = false,
	disabledReason,
}: {
	active: boolean;
	label: string;
	onClick: () => void;
	disabled?: boolean;
	disabledReason?: string;
}) {
	return (
		<button
			type="button"
			aria-pressed={active}
			disabled={disabled}
			title={disabled ? disabledReason : undefined}
			className={`minds-pressable relative h-6 rounded-md px-2.5 text-2xs transition-colors focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:cursor-default disabled:opacity-40 ${
				active
					? "bg-[var(--tint-soft)] font-medium text-foreground"
					: "text-muted-foreground hover:bg-accent hover:text-foreground"
			}`}
			onClick={onClick}
		>
			{label}
		</button>
	);
}
