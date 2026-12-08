import { useThemeStore, useThemeSync } from "@minds/ui";
import { lazy, Suspense, useEffect, useState } from "react";
import { isTauriHost, windowMaterial } from "../bridge";
import { ApprovalBadge } from "../components/approval-badge";
import { ModelPicker } from "../components/model-picker";
import { NavRail, type View } from "../components/nav-rail";
import { RuntimeStatusDot } from "../components/runtime-status-dot";
import { ThemeSwitcher } from "../components/theme-switcher";
import { ViewBoundary } from "../components/view-boundary";
import { canAbort, useConversationStore } from "../features/conversation/model/conversation-store";
import { getDemoRuntimeId, getRuntimePort } from "../features/conversation/model/runtime-port";
import { newSessionId } from "../features/conversation/model/session-id";
import { ConversationView } from "../features/conversation/ui/conversation-view";
import { UsagePanel } from "../features/conversation/ui/usage-panel";
import { useGlassOverlay } from "../features/glass/model/use-glass-overlay";
import { commands } from "../features/palette/model/command-registry";
import { registerDefaultCommands } from "../features/palette/model/default-commands";
import { CommandPalette } from "../features/palette/ui/command-palette";
import { useSessionListStore } from "../features/sessions/model/session-list-store";
import { BranchTreeView } from "../features/sessions/ui/branch-tree-view";
import { SessionList } from "../features/sessions/ui/session-list";
import { SessionSearch } from "../features/sessions/ui/session-search";
import { applyAppearance, readAppearance } from "../features/settings/model/appearance";
import { SettingsView } from "../features/settings/ui/settings-view";
import { installCommand } from "../features/setup/model/wizard-state";
import {
	savedApprovalMode,
	setupCompleted,
	useWizardStore,
} from "../features/setup/model/wizard-store";
import { SetupWizard } from "../features/setup/ui/setup-wizard";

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
 * the bundled script. The choice is made once and stored with the session.
 */
function useRuntimeId(): string | null {
	const [runtimeId, setRuntimeId] = useState<string | null>(null);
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
	}, []);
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
	const usage = useConversationStore((state) => state.usage);
	const model = useConversationStore((state) => state.model);
	const [paletteOpen, setPaletteOpen] = useState(false);
	const setTheme = useThemeStore((state) => state.setMode);
	const [view, setView] = useState<View>("conversation");
	// Two ways to read the sidebar: the list of sessions, or the current one's
	// branches. The tree only makes sense for the session that is open.
	const [sidebarMode, setSidebarMode] = useState<"list" | "branches">("list");

	useEffect(() => {
		if (!completed || !runtimeId) return;
		// A webview reload leaves the shell holding the previous session with
		// its runtime still running. Taking that back beats opening a fresh
		// session the user never asked for.
		void (async () => {
			const recovered = await recoverExisting();
			if (!recovered) void open(NEW_SESSION, runtimeId);
		})();
	}, [completed, open, recoverExisting, runtimeId]);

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

	// The glass overlay: the shell opens it and answers what it asks for.
	useGlassOverlay({ runtimeId, switchTo });

	useEffect(() => {
		registerDefaultCommands({
			openPalette: () => setPaletteOpen(true),
			navigate: setView,
			reloadSessions: () => void useSessionListStore.getState().load(),
			toggleTheme: () => {
				const mode = useThemeStore.getState().mode;
				const next = mode === "dark" ? "light" : mode === "light" ? "system" : "dark";
				setTheme(next);
			},
		});
	}, [setTheme]);

	// Keyboard shortcuts, in one place.
	//
	// The palette lists `Ctrl N` and `Esc` as shortcuts; before this they were
	// labels with nothing behind them, which is worse than no label — a user who
	// tries the shortcut and sees nothing happen assumes the feature is broken.
	useEffect(() => {
		const onKey = (event: KeyboardEvent): void => {
			const meta = event.ctrlKey || event.metaKey;
			if (meta && event.key.toLowerCase() === "k") {
				event.preventDefault();
				setPaletteOpen((current) => !current);
				return;
			}
			if (meta && event.key.toLowerCase() === "n") {
				event.preventDefault();
				// Routed through the registry rather than a second copy: the palette
				// entry owns the behaviour, so the shortcut cannot drift from it.
				void commands.run("session.new");
				return;
			}
			if (event.key === "Escape") {
				if (paletteOpen) {
					event.preventDefault();
					setPaletteOpen(false);
					return;
				}
				// Escape aborts a running turn, which is the muscle memory every
				// terminal agent trains — but only while one is running.
				if (canAbort(useConversationStore.getState())) {
					event.preventDefault();
					void useConversationStore.getState().abort();
				}
			}
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [paletteOpen]);

	return (
		<div className="flex h-full bg-background text-foreground">
			<CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
			<NavRail active={view} onSelect={setView} />
			<div className="flex min-w-0 flex-1 flex-col">
				<header className="flex h-11 shrink-0 items-center gap-3 border-b border-border px-4">
					<span className="text-sm font-medium tracking-tight">Minds</span>
					{sessionTitle && completed && (
						<>
							<span aria-hidden="true" className="text-muted-foreground">
								/
							</span>
							<span className="truncate text-sm text-muted-foreground">{sessionTitle}</span>
						</>
					)}
					<div className="ml-auto flex items-center gap-3">
						{completed && <ModelPicker sessionId={sessionId} model={model} />}
						{completed && <ApprovalBadge mode={savedApprovalMode()} />}
						<RuntimeStatusDot />
						<ThemeSwitcher />
					</div>
				</header>

				{!completed ? (
					<main className="flex min-h-0 flex-1 flex-col overflow-y-auto">
						<SetupShell />
					</main>
				) : view === "workspace" ? (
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
				) : view === "settings" ? (
					<SettingsView />
				) : (
					// Two columns as in the design doc §12.1: the session list, then the
					// conversation. The list is read-only over the runtime's own files.
					<div className="flex min-h-0 flex-1">
						<aside className="flex w-48 shrink-0 flex-col border-r border-border xl:w-60">
							<div className="flex items-center gap-1 px-3 pt-3 pb-1.5">
								<button
									type="button"
									aria-pressed={sidebarMode === "list"}
									className={
										sidebarMode === "list"
											? "rounded-md px-1.5 py-0.5 text-2xs font-medium"
											: "rounded-md px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent"
									}
									onClick={() => setSidebarMode("list")}
								>
									会话
								</button>
								<button
									type="button"
									aria-pressed={sidebarMode === "branches"}
									disabled={!sessionId}
									title={sessionId ? "查看这个会话的分支结构" : "先打开一个会话"}
									className={
										sidebarMode === "branches"
											? "rounded-md px-1.5 py-0.5 text-2xs font-medium"
											: "rounded-md px-1.5 py-0.5 text-2xs text-muted-foreground hover:bg-accent disabled:opacity-40"
									}
									onClick={() => setSidebarMode("branches")}
								>
									分支
								</button>
							</div>
							{sidebarMode === "list" && (
								<SessionSearch
									onOpen={(id) => {
										// A hit knows its session; the working directory comes from the
										// index, so the list is asked rather than guessed.
										const found = useSessionListStore
											.getState()
											.sessions.find((session) => session.id === id);
										if (!found) return;
										void switchTo(
											{ sessionId: found.id, cwd: found.cwd, title: found.title },
											runtimeId ?? "omp",
										);
									}}
								/>
							)}
							{sidebarMode === "branches" && sessionId ? (
								<div className="flex min-h-0 flex-1 flex-col">
									<BranchTreeView
										sessionId={sessionId}
										onChanged={() => void useSessionListStore.getState().load()}
									/>
								</div>
							) : (
								<div className="min-h-0 flex-1 overflow-y-auto pb-3">
									<SessionList
										activeId={sessionId}
										onOpen={(session) => {
											// The runtime needs the session's own working directory to
											// find it; the index is the only place that knows it.
											// `switchTo` paints the transcript from disk first and only
											// then tears the old runtime down, so the click is instant.
											void switchTo(
												{ sessionId: session.id, cwd: session.cwd, title: session.title },
												runtimeId ?? "omp",
											);
										}}
									/>
								</div>
							)}
							<div className="border-t border-border p-2">
								<UsagePanel usage={usage} sessionId={sessionId ?? undefined} />
							</div>
						</aside>
						<main className="mx-auto flex min-h-0 min-w-0 flex-1 flex-col px-6 py-5">
							<div className="mx-auto flex min-h-0 w-full max-w-[760px] flex-1 flex-col px-1">
								<ConversationView />
							</div>
						</main>
					</div>
				)}
			</div>
		</div>
	);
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
	const detecting = state.step === "detecting";

	useEffect(() => {
		if (!detecting) return;
		void runDetection();
	}, [detecting, runDetection]);

	return (
		<SetupWizard
			state={state}
			platform={state.platform}
			installCommandFor={installCommand}
			onRetryDetection={() => void runDetection()}
			onBeginDownload={state.beginDownload}
			onCopyCommand={state.copyInstallCommand}
			onProviderContinue={state.resolveProvider}
			onChooseMode={state.setApprovalMode}
			onFinish={state.finish}
			onBack={state.goBack}
			onRetry={state.retry}
		/>
	);
}
