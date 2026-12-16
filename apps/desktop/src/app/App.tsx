import { useThemeSync } from "@minds/ui";
import { lazy, type ReactNode, Suspense, useCallback, useEffect, useState } from "react";
import { isTauriHost, windowMaterial } from "../bridge";
import { NavRail, type View } from "../components/nav-rail";
import { ViewBoundary } from "../components/view-boundary";
import { useConversationStore } from "../features/conversation/model/conversation-store";
import { getDemoRuntimeId, getRuntimePort } from "../features/conversation/model/runtime-port";
import { newSessionId } from "../features/conversation/model/session-id";
import { ConversationView } from "../features/conversation/ui/conversation-view";
import { RequestModalHost } from "../features/conversation/ui/request-modal";
import { useEngineStore } from "../features/engine/model/engine-store";
import { useGlassOverlay } from "../features/glass/model/use-glass-overlay";
import { useTourReplayStore } from "../features/onboarding/model/tour-replay-store";
import { applyAppearance, readAppearance } from "../features/settings/model/appearance";
import { useSettingsFocusStore } from "../features/settings/model/settings-focus";
import { setupCompleted, useWizardStore } from "../features/setup/model/wizard-store";
import { useShellStore } from "../features/shell/model/shell-store";
import { useSidebarResize } from "../features/shell/model/use-sidebar-resize";
import { useWorkbenchLayout } from "../features/shell/model/use-workbench-layout";
import { AppHeader } from "../features/shell/ui/app-header";
import { ContextPanel } from "../features/shell/ui/context-panel";
import { SessionSidebar, type SidebarMode } from "../features/shell/ui/session-sidebar";
import { WorkbenchStart } from "../features/shell/ui/workbench-start";
import { workspaceName } from "../features/shell/ui/workspace-selector";
import { useOpenTargetStore } from "../features/workspace/model/open-target-store";
import { useTaskWorkspaceStore } from "../features/workspace/model/task-workspace-store";
import { useSessionWorkspace } from "../features/workspace/model/use-session-workspace";
import { useWorkspaceStore } from "../features/workspace/model/workspace-store";
import { SetupShell } from "./setup-shell";
import { useShellCommands } from "./use-shell-commands";
import { useShellShortcuts } from "./use-shell-shortcuts";

// Keep Monaco and xterm out of the conversation startup bundle.
const WorkspaceView = lazy(async () => {
	const module = await import("../features/workspace/ui/workspace-view");
	return { default: module.WorkspaceView };
});

const SettingsView = lazy(async () => {
	const module = await import("../features/settings/ui/settings-view");
	return { default: module.SettingsView };
});

const TraceView = lazy(async () => {
	const module = await import("../features/trace/ui/trace-view");
	return { default: module.TraceView };
});

const ToolsView = lazy(async () => {
	const module = await import("../features/tools/ui/tools-view");
	return { default: module.ToolsView };
});

const CommandPalette = lazy(async () => {
	const module = await import("../features/palette/ui/command-palette");
	return { default: module.CommandPalette };
});

const WelcomeTour = lazy(async () => {
	const module = await import("../features/onboarding/ui/welcome-tour");
	return { default: module.WelcomeTour };
});

/** A fresh UUID — OMP refuses non-UUID session ids. */
const NEW_SESSION = { sessionId: newSessionId(), cwd: null, title: null } as const;

/** Pick the runtime: real OMP wins, synthetic fallback for browser preview. */
function useRuntimeId(): string | null {
	const [runtimeId, setRuntimeId] = useState<string | null>(null);
	const revision = useEngineStore((state) => state.revision);
	// biome-ignore lint/correctness/useExhaustiveDependencies: revision is the trigger — the body asks the host afresh rather than reading it
	useEffect(() => {
		let cancelled = false;
		void (async () => {
			if (!isTauriHost) {
				if (!cancelled) setRuntimeId(getDemoRuntimeId());
				return;
			}
			try {
				const port = getRuntimePort();
				const runtimes = await port.listRuntimes();
				if (!cancelled) setRuntimeId(runtimes[0]?.id ?? getDemoRuntimeId());
			} catch {
				if (!cancelled) setRuntimeId(getDemoRuntimeId());
			}
		})();
		return () => {
			cancelled = true;
		};
	}, [revision]);
	return runtimeId;
}

/** First-run gate: wizard takes over until complete. */
function useHasCompletedSetup(): boolean {
	const [completed, setCompleted] = useState(() => setupCompleted());
	const step = useWizardStore((state) => state.step);

	useEffect(() => {
		if (step === "done") setCompleted(true);
	}, [step]);

	return completed;
}

function WorkbenchPage({
	show,
	title,
	children,
}: {
	show: boolean;
	title: string;
	children: ReactNode;
}) {
	return (
		<div className={show ? "flex min-h-0 min-w-0 flex-1" : "hidden"}>
			<ViewBoundary title={`${title}加载失败。`}>
				<Suspense
					fallback={
						<p className="m-auto text-sm text-muted-foreground" role="status">
							正在加载{title}…
						</p>
					}
				>
					{children}
				</Suspense>
			</ViewBoundary>
		</div>
	);
}

export function App() {
	useThemeSync();

	// Restore material preference before first paint of the shell. CSS keys off
	// these attributes, so nothing here touches element styles.
	applyAppearance(readAppearance());

	const completed = useHasCompletedSetup();
	const tourReplayRequested = useTourReplayStore((state) => state.requested);
	const open = useConversationStore((state) => state.open);
	const recoverExisting = useConversationStore((state) => state.recoverExisting);
	const sessionTitle = useConversationStore((state) => state.sessionTitle);
	const runtimeId = useRuntimeId();
	const switchTo = useConversationStore((state) => state.switchTo);
	const sessionId = useConversationStore((state) => state.sessionId);
	const cwd = useConversationStore((state) => state.cwd);
	const model = useConversationStore((state) => state.model);
	const pendingRequests = useConversationStore((state) => state.pendingRequests);
	const [paletteOpen, setPaletteOpen] = useState(false);
	const [view, setView] = useState<View>("conversation");
	const [workspaceVisited, setWorkspaceVisited] = useState(false);
	const [tracesVisited, setTracesVisited] = useState(false);
	const [toolsVisited, setToolsVisited] = useState(false);
	useEffect(() => {
		if (view === "workspace") setWorkspaceVisited(true);
		if (view === "traces") setTracesVisited(true);
		if (view === "tools") setToolsVisited(true);
	}, [view]);
	const [sidebarMode, setSidebarMode] = useState<SidebarMode>("list");

	const sidebarWidth = useShellStore((state) => state.sidebarWidth);
	const { sidebarCollapsed, toggleSidebar } = useWorkbenchLayout(
		view === "conversation",
		pendingRequests.length,
	);
	const setPanelMode = useShellStore((state) => state.setPanelMode);
	const { onPointerDown: onResizePointerDown } = useSidebarResize();
	const openTarget = useOpenTargetStore((state) => state.open);
	const setActiveWorkspace = useWorkspaceStore((state) => state.setActive);
	const addPicked = useWorkspaceStore((state) => state.addPicked);
	const { workspace } = useSessionWorkspace(cwd);
	const expanded = completed && !sidebarCollapsed && view !== "settings";

	useEffect(() => {
		if (!completed || !runtimeId) return;
		// Recover existing session on webview reload.
		void (async () => {
			const recovered = await recoverExisting().catch(() => false);
			if (!recovered && !useConversationStore.getState().sessionId) {
				void open(NEW_SESSION, runtimeId);
			}
		})();
	}, [completed, open, recoverExisting, runtimeId]);

	const startTask = useCallback(
		(workspaceId?: string) => {
			if (!runtimeId || !completed) return;
			setView("conversation");
			const sessionId = newSessionId();
			void switchTo({ sessionId, cwd: null, title: null, workspaceId }, runtimeId);
			if (useConversationStore.getState().sessionId !== sessionId) return;
			if (workspaceId) setActiveWorkspace(workspaceId);
			useTaskWorkspaceStore.getState().bind(sessionId, workspaceId ?? null);
		},
		[completed, runtimeId, setActiveWorkspace, switchTo],
	);
	const startNewTask = useCallback(() => {
		const id =
			view === "workspace" ? useWorkspaceStore.getState().activeId : (workspace?.id ?? null);
		startTask(id ?? undefined);
	}, [startTask, view, workspace?.id]);
	const pickProject = async () => {
		const project = await addPicked();
		if (project) startTask(project.id);
	};
	const openConnections = () => {
		useSettingsFocusStore.getState().open("models");
		setView("settings");
	};

	// Mark document when native window material is active.
	useEffect(() => {
		if (!isTauriHost) return;
		let cancelled = false;
		void (async () => {
			const material = await windowMaterial();
			if (!cancelled && material?.native) {
				document.documentElement.classList.add("has-window-material");
			}
		})();
		return () => {
			cancelled = true;
		};
	}, []);

	useGlassOverlay({ runtimeId, switchTo });
	useShellCommands({ runtimeId, setPaletteOpen, setView, startNewTask, toggleSidebar, view });
	useShellShortcuts({
		enabled: completed && !tourReplayRequested,
		paletteOpen,
		setPaletteOpen,
		setView,
		toggleSidebar,
	});

	useEffect(() => {
		document.addEventListener("contextmenu", shellContextMenu);
		return () => document.removeEventListener("contextmenu", shellContextMenu);
	}, []);

	/** Open path in workspace. */
	const handleOpenPath = useCallback(
		(path: string, kind: "file" | "diff" | "checks") => {
			void openTarget(path, kind);
			setView("workspace");
		},
		[openTarget],
	);

	/** Handle workspace selection from header. */
	const handleOpenWorkspace = useCallback(
		(id: string) => {
			setActiveWorkspace(id);
			if (view !== "workspace") startTask(id);
		},
		[setActiveWorkspace, startTask, view],
	);

	return (
		<div className="workbench-shell flex h-full bg-background text-foreground">
			{paletteOpen && (
				<Suspense fallback={null}>
					<CommandPalette open onClose={() => setPaletteOpen(false)} />
				</Suspense>
			)}
			<RequestModalHost key={sessionId} />
			<NavRail
				active={view}
				onSelect={setView}
				onNewTask={startNewTask}
				ready={completed}
				expanded={expanded}
				width={sidebarWidth}
			>
				{view === "conversation" && (
					<div className="min-h-0 flex-1">
						<SessionSidebar
							mode={sidebarMode}
							onModeChange={setSidebarMode}
							runtimeId={runtimeId}
							onShowUsage={() => setPanelMode("usage")}
						/>
					</div>
				)}
				<hr
					aria-orientation="vertical"
					aria-label="调整会话侧栏宽度"
					className="absolute inset-y-0 -right-1 z-10 w-2 cursor-col-resize border-0"
					onPointerDown={onResizePointerDown}
				/>
			</NavRail>
			<div className="workbench-stage flex min-w-0 flex-1 flex-col">
				<AppHeader
					setup={!completed}
					view={view}
					cwd={cwd}
					sessionTitle={completed ? sessionTitle : null}
					sessionId={sessionId}
					model={model}
					sidebarCollapsed={sidebarCollapsed}
					onToggleSidebar={toggleSidebar}
					onOpenPalette={() => setPaletteOpen(true)}
					onOpenWorkspace={handleOpenWorkspace}
					pendingCount={pendingRequests.length}
					onShowPending={() => {
						setView("conversation");
						setPanelMode("auto");
					}}
				/>

				{/* Task details share this row with the transcript, never cover it. */}
				<div className="relative flex min-h-0 flex-1">
					{!completed ? (
						<main className="flex min-h-0 flex-1 flex-col overflow-y-auto">
							<SetupShell />
						</main>
					) : null}
					{/* Kept mounted once visited for handoff. */}
					{completed && workspaceVisited && (
						<WorkbenchPage title="工作区" show={view === "workspace"}>
							<WorkspaceView />
						</WorkbenchPage>
					)}
					{completed && tracesVisited && (
						<WorkbenchPage title="运行记录" show={view === "traces"}>
							<TraceView />
						</WorkbenchPage>
					)}
					{completed && toolsVisited && (
						<WorkbenchPage title="工具箱" show={view === "tools"}>
							<ToolsView />
						</WorkbenchPage>
					)}
					{!completed ||
					view === "workspace" ||
					view === "traces" ||
					view === "tools" ? null : view === "settings" ? (
						<ViewBoundary title="设置加载失败。">
							<Suspense
								fallback={
									<p className="p-6 text-sm" role="status">
										正在打开设置…
									</p>
								}
							>
								<SettingsView onOpenConversation={() => setView("conversation")} />
							</Suspense>
						</ViewBoundary>
					) : (
						<main className="flex min-h-0 min-w-0 flex-1 flex-col">
							<ConversationView
								onOpenPath={handleOpenPath}
								emptyContent={
									<WorkbenchStart
										workspaceName={workspace?.name ?? (cwd ? workspaceName(cwd) : null)}
										onPickFolder={() => void pickProject()}
										onStartInWorkspace={startTask}
										onOpenConnections={openConnections}
									/>
								}
							/>
						</main>
					)}
					{completed && view === "conversation" && <ContextPanel />}
					{completed && tourReplayRequested && (
						<div className="absolute inset-0 z-30 flex flex-col overflow-y-auto bg-background">
							<ViewBoundary title="新手教程加载失败。">
								<Suspense
									fallback={
										<div className="flex flex-1 items-center justify-center" aria-busy="true">
											<span className="text-2xs text-muted-foreground">正在加载教程…</span>
										</div>
									}
								>
									<WelcomeTour
										doneLabel="完成"
										onDone={() => useTourReplayStore.getState().clear()}
									/>
								</Suspense>
							</ViewBoundary>
						</div>
					)}
				</div>
			</div>
		</div>
	);
}

function shellContextMenu(event: MouseEvent): void {
	if (!(event.target instanceof Element) || !event.target.closest(".workbench-shell")) return;
	if (event.target.closest("input, textarea, [contenteditable], .monaco-editor, .xterm")) return;
	event.preventDefault();
}
