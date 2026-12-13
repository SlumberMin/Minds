import { create } from "zustand";

import { isTauriHost } from "../../../bridge/host";
import type {
	ExecutionResult,
	ToolCategory,
	ToolExecution,
	ToolManifest,
	ToolPermission,
} from "../api/tools-api";

export type {
	ExecutionPolicy,
	ExecutionResult,
	ExecutorRef,
	Platform,
	ToolAnnotations,
	ToolCategory,
	ToolExecution,
	ToolManifest,
	ToolPermission,
} from "../api/tools-api";

// The shell's command registry reads cached tool names at startup. Only the
// palette and tools view need the IPC implementation and result parsers.
const loadToolsApi = () => import("../api/tools-api");

interface ToolsState {
	tools: ToolManifest[];
	executions: ToolExecution[];
	permissions: ToolPermission[];
	selectedToolId: string | null;
	isLoading: boolean;
	error: string | null;
	lastResult: ExecutionResult | null;
	isExecuting: boolean;

	load: () => Promise<void>;
	execute: (
		toolId: string,
		args: Record<string, unknown>,
		sessionId: string | null,
	) => Promise<void>;
	refreshExecutions: () => Promise<void>;
	setToolPermission: (toolId: string, decision: "allow" | "deny" | "ask") => Promise<void>;
	discoverMcp: () => Promise<number>;
	setTools: (tools: ToolManifest[]) => void;
	setExecutions: (executions: ToolExecution[]) => void;
	setPermissions: (permissions: ToolPermission[]) => void;
	selectTool: (toolId: string | null) => void;
	setLoading: (loading: boolean) => void;
	setError: (error: string | null) => void;

	getToolById: (id: string) => ToolManifest | undefined;
	getToolsByCategory: (category: ToolCategory) => ToolManifest[];
	getRecentExecutions: (limit?: number) => ToolExecution[];
}

export const useToolsStore = create<ToolsState>((set, get) => ({
	tools: [],
	executions: [],
	permissions: [],
	selectedToolId: null,
	isLoading: false,
	error: null,
	lastResult: null,
	isExecuting: false,

	load: async () => {
		if (!isTauriHost) return;
		set({ isLoading: true, error: null });
		try {
			const { listTools, listExecutions, listPermissions } = await loadToolsApi();
			const [tools, executions, permissions] = await Promise.all([
				listTools(),
				listExecutions(),
				listPermissions(),
			]);
			const selectedToolId = get().selectedToolId;
			set({
				tools,
				executions,
				permissions,
				isLoading: false,
				selectedToolId: tools.some((tool) => tool.id === selectedToolId) ? selectedToolId : null,
			});
		} catch (err) {
			set({ error: String(err), isLoading: false });
		}
	},

	execute: async (toolId, args, sessionId) => {
		set({ isExecuting: true, error: null, lastResult: null });
		try {
			const { executeTool } = await loadToolsApi();
			const result = await executeTool(toolId, args, sessionId);
			set({ lastResult: get().selectedToolId === toolId ? result : null, isExecuting: false });
		} catch (err) {
			set({ error: String(err), isExecuting: false });
		} finally {
			await get().refreshExecutions();
		}
	},

	refreshExecutions: async () => {
		if (!isTauriHost) return;
		try {
			const { listExecutions } = await loadToolsApi();
			const executions = await listExecutions();
			set({ executions });
		} catch {
			// best-effort refresh
		}
	},

	setToolPermission: async (toolId, decision) => {
		const { setPermission } = await loadToolsApi();
		await setPermission(toolId, decision);
		await get().load();
	},

	discoverMcp: async () => {
		try {
			const { discoverMcpTools } = await loadToolsApi();
			return await discoverMcpTools();
		} finally {
			// Partial discovery can still add or retire tools.
			await get().load();
		}
	},

	setTools: (tools) => set({ tools }),
	setExecutions: (executions) => set({ executions }),
	setPermissions: (permissions) => set({ permissions }),
	selectTool: (toolId) => set({ selectedToolId: toolId, lastResult: null }),
	setLoading: (loading) => set({ isLoading: loading }),
	setError: (error) => set({ error }),

	getToolById: (id) => get().tools.find((t) => t.id === id),
	getToolsByCategory: (category) => get().tools.filter((t) => t.category === category),
	getRecentExecutions: (limit = 50) => get().executions.slice(0, limit),
}));
