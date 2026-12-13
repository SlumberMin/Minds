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

export function errorText(err: unknown) {
	return err instanceof Error ? err.message : String(err);
}

export async function readTools<T>(request: Promise<T>): Promise<T> {
	let timer: ReturnType<typeof setTimeout> | undefined;
	try {
		return await Promise.race([
			request,
			new Promise<never>((_, reject) => {
				timer = setTimeout(() => reject(new Error("读取超时")), 60_000);
			}),
		]);
	} finally {
		clearTimeout(timer);
	}
}

let catalogRequest = 0;
let historyRequest = 0;

interface ToolsState {
	tools: ToolManifest[];
	executions: ToolExecution[];
	permissions: ToolPermission[];
	selectedToolId: string | null;
	isLoading: boolean;
	error: string | null;
	permissionError: string | null;
	historyError: string | null;
	executionError: string | null;
	lastResult: ExecutionResult | null;
	resultToolId: string | null;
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
	permissionError: null,
	historyError: null,
	executionError: null,
	lastResult: null,
	resultToolId: null,
	isExecuting: false,

	load: async () => {
		if (!isTauriHost) return;
		const request = ++catalogRequest;
		set({ isLoading: true, error: null });
		try {
			const { listTools, listPermissions } = await loadToolsApi();
			if (request !== catalogRequest) return;
			const [catalog, rules] = await Promise.allSettled([
				readTools(listTools()),
				readTools(listPermissions()),
				get().refreshExecutions(),
			]);
			if (request !== catalogRequest) return;
			if (catalog.status === "rejected") throw catalog.reason;
			const tools = catalog.value;
			const selectedToolId = get().selectedToolId;
			set({
				tools,
				permissions: rules.status === "fulfilled" ? rules.value : [],
				permissionError: rules.status === "rejected" ? errorText(rules.reason) : null,
				isLoading: false,
				selectedToolId: tools.some((tool) => tool.id === selectedToolId) ? selectedToolId : null,
			});
		} catch (err) {
			if (request === catalogRequest) set({ error: errorText(err), isLoading: false });
		}
	},

	execute: async (toolId, args, sessionId) => {
		if (get().isExecuting) return;
		set({ isExecuting: true, resultToolId: toolId, executionError: null, lastResult: null });
		try {
			const { executeTool } = await loadToolsApi();
			const result = await executeTool(toolId, args, sessionId);
			set({ lastResult: result, isExecuting: false });
		} catch (err) {
			set({ executionError: errorText(err), isExecuting: false });
		} finally {
			await get().refreshExecutions();
		}
	},

	refreshExecutions: async () => {
		if (!isTauriHost) return;
		const request = ++historyRequest;
		try {
			const { listExecutions } = await loadToolsApi();
			const executions = await readTools(listExecutions());
			if (request === historyRequest) set({ executions, historyError: null });
		} catch (err) {
			if (request === historyRequest) set({ historyError: errorText(err) });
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
	selectTool: (toolId) => set({ selectedToolId: toolId }),
	setLoading: (loading) => set({ isLoading: loading }),
	setError: (error) => set({ error }),

	getToolById: (id) => get().tools.find((t) => t.id === id),
	getToolsByCategory: (category) => get().tools.filter((t) => t.category === category),
	getRecentExecutions: (limit = 50) => get().executions.slice(0, limit),
}));
