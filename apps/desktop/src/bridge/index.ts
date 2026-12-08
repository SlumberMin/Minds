export {
	type AgentSummary,
	type AgentsSnapshot,
	agentsSetDisabled,
	agentsSnapshot,
	parseAgentsSnapshot,
} from "./agents";
export {
	type GitFileChange,
	type GitWorktree,
	gitCommit,
	gitDiff,
	gitStage,
	gitStatus,
	gitUnstage,
	gitWorktrees,
	type RepositoryState,
} from "./git";
export {
	cacheSettings,
	diagnosticsPath,
	diagnosticsReport,
	listModels,
	listSettings,
	logFromRenderer,
	type ModelEntry,
	modelsSnapshot,
	type SettingEntry,
	saveDiagnostics,
	setSetting,
	settingsSnapshot,
	switchModel,
} from "./settings";
export const isTauriHost: boolean =
	typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export {
	type McpServer,
	type McpServerInput,
	type McpSnapshot,
	mcpRemoveServer,
	mcpSetEnabled,
	mcpSnapshot,
	mcpUpsertServer,
} from "./mcp";
export {
	detectRuntime,
	type MaterialInfo,
	type RuntimeInfoDto,
	windowMaterial,
} from "./runtime";
export { TauriRuntimePort } from "./runtime-port";
export {
	type ContextUsageDto,
	checkSessionLease,
	type LoginProviderDto,
	loginProviders,
	type SessionLeaseDto,
	type SessionStatsDto,
	sessionStats,
} from "./runtime-query";
export { onSessionsChanged, SESSIONS_CHANGED } from "./session-events";
export {
	type BranchNode,
	type BranchTree,
	forkSession,
	listOpenSessions,
	listSessions,
	navigateTree,
	readSessionHistory,
	renameSession,
	type SearchHit,
	type SessionHistoryDto,
	type SessionSummaryDto,
	searchSessions,
	sessionTree,
} from "./sessions";
export {
	parseSkillsSnapshot,
	type SkillSummary,
	type SkillsSnapshot,
	skillsSetIgnored,
	skillsSnapshot,
} from "./skills";
export {
	closeTerminal,
	onTerminalOutput,
	openTerminal,
	resizeTerminal,
	writeTerminal,
} from "./terminal";
export {
	addWorkspace,
	type CheckpointDto,
	type DirEntryDto,
	type DirListingDto,
	listCheckpoints,
	listWorkspaceDir,
	listWorkspaces,
	readWorkspaceFile,
	restoreCheckpoint,
	type WorkspaceDto,
	writeWorkspaceFile,
} from "./workspace";
