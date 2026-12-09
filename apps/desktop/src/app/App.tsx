import { useThemeSync } from "@minds/ui";
import { lazy, Suspense, useCallback, useEffect, useState } from "react";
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
import { tourSeen, WelcomeTour } from "../features/onboarding/ui/welcome-tour";
import { CommandPalette } from "../features/palette/ui/command-palette";
import { applyAppearance, readAppearance } from "../features/settings/model/appearance";
import { useSettingsFocusStore } from "../features/settings/model/settings-focus";
import { installCommand } from "../features/setup/model/wizard-state";
import { setupCompleted, useWizardStore } from "../features/setup/model/wizard-store";
import { SetupWizard } from "../features/setup/ui/setup-wizard";
import { useShellStore } from "../features/shell/model/shell-store";
import { useLayoutTier } from "../features/shell/model/use-layout-tier";
import { useSidebarResize } from "../features/shell/model/use-sidebar-resize";
import { AppHeader } from "../features/shell/ui/app-header";
import { ContextPanel } from "../features/shell/ui/context-panel";
import { SessionSidebar, type SidebarMode } from "../features/shell/ui/session-sidebar";
import { WorkbenchStart } from "../features/shell/ui/workbench-start";
import { workspaceName } from "../features/shell/ui/workspace-selector";
import { useOpenTargetStore } from "../features/workspace/model/open-target-store";
import { useTaskWorkspaceStore } from "../features/workspace/model/task-workspace-store";
import { useSessionWorkspace } from "../features/workspace/model/use-session-workspace";
import { useWorkspaceStore } from "../features/workspace/model/workspace-store";
import { useShellCommands } from "./use-shell-commands";
import { useShellShortcuts } from "./use-shell-shortcuts";

/**
 * The workbench is loaded on demand.
 *
 * Its view imports Monaco and xterm, which together are most of the bundle.
 * Importing it eagerly made the entry chunk 3.5 MB, so every launch parsed the
 * editor before it could paint the conversation — the single biggest cost in
 * startup. Splitting it keeps the conversation path small and pays for the
 * editor only when the user opens a workspace.
 */
const WorkspaceView = lazy(async () => {
	const module = await import("../features/workspace/ui/workspace-view");
	return { default: module.WorkspaceView };
});

const SettingsView = lazy(async () => {
	const module = await import("../features/settings/ui/settings-view");
	return { default: module.SettingsView };
});

/**
 * The conversation a launch starts on.
 *
 * A fresh UUID, because OMP refuses `--session-id` values that are not one and
 * exits before the RPC handshake. The synthetic runtime does not care, so the
 * same id works in the browser preview.
 */
const NEW_SESSION = { sessionId: newSessionId(), cwd: null, title: null } as const;

/**
 * Pick the runtime to open.
 *
 * In the desktop shell a real OMP install wins: `list_runtimes` reports it
 * first. The browser preview only has the synthetic runtime, so it keeps using
 * the bundled script. The choice is stored with the session, and it is made
 * again whenever the engine store has a new answer: an engine downloaded or
 * re-detected in this window must be picked up without a restart.
 */
function useRuntimeId(): string | null {
	const [runtimeId, setRuntimeId] = useState<string | null>(null);
	const revision = useEngineStore((state) => state.revision);
	// biome-ignore lint/correctness/useExhaustiveDependencies: revision is the trigger — the body asks the host afresh rather than reading it
	useEffect(() => {
		let cancelled = false;
		void (async () => {
			const { isTauriHost } = await import("../bridge");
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

/**
 * First-run gate. The wizard takes over the whole window until it completes;
 * afterwards the conversation shell is shown. Phase 1 line A always runs on the
 * synthetic runtime, so the wizard is a walkthrough of the real flow rather
 * than a hard requirement — but a user who never installed OMP still sees it.
 */
function useHasCompletedSetup(): boolean {
	const [completed, setCompleted] = useState(() => setupCompleted());
	const step = useWizardStore((state) => state.step);

	useEffect(() => {
		if (step === "done") setCompleted(true);
	}, [step]);

	return completed;
}

export function App() {
	useThemeSync();

	// Restore material preference before first paint of the shell. CSS keys off
	// these attributes, so nothing here touches element styles.
	applyAppearance(readAppearance());

	const completed = useHasCompletedSetup();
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
	useEffect(() => {
		if (view === "workspace") setWorkspaceVisited(true);
	}, [view]);
	// Two ways to read the sidebar: the list of sessions, or the current one's
	// branches. The tree only makes sense for the session that is open.
	const [sidebarMode, setSidebarMode] = useState<SidebarMode>("list");

	const tier = useLayoutTier();
	const sidebarWidth = useShellStore((state) => state.sidebarWidth);
	const sidebarCollapsed = useShellStore((state) => state.sidebarCollapsed);
	const toggleSidebar = useShellStore((state) => state.toggleSidebar);
	const setPanelMode = useShellStore((state) => state.setPanelMode);
	const { onPointerDown: onResizePointerDown } = useSidebarResize();
	const openTarget = useOpenTargetStore((state) => state.open);
	const setActiveWorkspace = useWorkspaceStore((state) => state.setActive);
	const addPicked = useWorkspaceStore((state) => state.addPicked);
	const { workspace } = useSessionWorkspace(cwd);
	const expanded = completed && !sidebarCollapsed && view !== "settings";

	useEffect(() => {
		if (!completed || !runtimeId) return;
		// A webview reload leaves the shell holding the previous session with
		// its runtime still running. Taking that back beats opening a fresh
		// session the user never asked for.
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
			if (workspaceId) setActiveWorkspace(workspaceId);
			const sessionId = newSessionId();
			useTaskWorkspaceStore.getState().bind(sessionId, workspaceId ?? null);
			void switchTo({ sessionId, cwd: null, title: null, workspaceId }, runtimeId);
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

	// Commands are registered once; the palette reads the registry at open time.
	// Mark the document when a real OS material is behind the window, so the body
	// can be transparent. Without the class the body stays opaque, which is the
	// correct fallback rather than a see-through hole onto the desktop.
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

	// The glass overlay: the shell answers what it asks for, and never opens it
	// on its own.
	useGlassOverlay({ runtimeId, switchTo });
	useShellCommands({ runtimeId, setPaletteOpen, setView, startNewTask });
	useShellShortcuts({ paletteOpen, setPaletteOpen, setView });

	useEffect(() => {
		document.addEventListener("contextmenu", shellContextMenu);
		return () => document.removeEventListener("contextmenu", shellContextMenu);
	}, []);

	/** A path in a tool call opens where the user can see it: the workspace. */
	const handleOpenPath = useCallback(
		(path: string, kind: "file" | "diff" | "checks") => {
			void openTarget(path, kind);
			setView("workspace");
		},
		[openTarget],
	);

	// Choosing a folder from the header never jumps views. In the workspace it
	// switches the folder shown; in a conversation a session cannot move, so it
	// starts a new task in that folder — the header then names the folder the
	// new task really runs in.
	const handleOpenWorkspace = useCallback(
		(id: string) => {
			setActiveWorkspace(id);
			if (view !== "workspace") startTask(id);
		},
		[setActiveWorkspace, startTask, view],
	);

	return (
		<div className="workbench-shell flex h-full bg-background text-foreground">
			<CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
			<RequestModalHost />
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
					onShowPending={() => setPanelMode("auto")}
				/>

				{/* The context panel sits beside whatever view is open, so a blocked
				    agent can be answered from the workspace and from settings too —
				    not only from the transcript. `relative` is what it floats
				    against when the window is too narrow for a fourth column. */}
				<div className="relative flex min-h-0 flex-1">
					{!completed ? (
						<main className="flex min-h-0 flex-1 flex-col overflow-y-auto">
							<SetupShell />
						</main>
					) : null}
					{/* Kept mounted once visited, so open files, buffers and the terminal
					    survive a trip to the transcript or settings (handoff §25.1). */}
					{completed && workspaceVisited && (
						<div className={view === "workspace" ? "flex min-h-0 min-w-0 flex-1" : "hidden"}>
							<ViewBoundary title="工作区加载失败。">
								<Suspense
									fallback={
										<div className="flex flex-1 items-center justify-center" aria-busy="true">
											<span className="text-2xs text-muted-foreground">正在加载工作区…</span>
										</div>
									}
								>
									<WorkspaceView />
								</Suspense>
							</ViewBoundary>
						</div>
					)}
					{!completed || view === "workspace" ? null : view === "settings" ? (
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
					<ContextPanel overlay={tier !== "wide"} />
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

/**
 * Owns the wizard's store subscriptions. Split out so the app shell does not
 * re-render on every wizard tick.
 *
 * Detection runs whenever the machine enters the `detecting` step — including
 * when the user navigates back to it — otherwise that step would sit on
 * "正在查找…" forever after a back navigation.
 */
function SetupShell() {
	const state = useWizardStore();
	const runDetection = useWizardStore((store) => store.runDetection);
	// First run: the tutorial comes before detection starts.
	const [touring, setTouring] = useState(() => !tourSeen());
	const detecting = state.step === "detecting" && !touring;

	useEffect(() => {
		if (!detecting) return;
		void runDetection();
	}, [detecting, runDetection]);

	if (touring) return <WelcomeTour onDone={() => setTouring(false)} />;
	return (
		<SetupWizard
			state={state}
			platform={state.platform}
			installCommandFor={installCommand}
			onRetryDetection={() => void runDetection()}
			onBeginDownload={state.beginDownload}
			onAcceptInstalled={state.acceptInstalled}
			onCopyCommand={state.copyInstallCommand}
			onProviderContinue={state.resolveProvider}
			onChooseMode={state.setApprovalMode}
			onFinish={state.finish}
			onBack={state.goBack}
			onRetry={state.retry}
		/>
	);
}
