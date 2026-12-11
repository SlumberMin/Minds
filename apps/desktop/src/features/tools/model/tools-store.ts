import { create } from "zustand";

import { isTauriHost } from "../../../bridge";
import {
	discoverMcpTools,
	executeTool,
	listExecutions,
	listPermissions,
	listTools,
	setPermission,
} from "../api/tools-api";

export interface ToolManifest {
	id: string;
	name: string;
	description: string;
	version: string;
	category: ToolCategory;
	packId?: string;
	inputSchema: unknown;
	outputSchema?: unknown;
	executor: ExecutorRef;
	platform: Platform[];
	dependencies: string[];
	annotations: ToolAnnotations;
	execution: ExecutionPolicy;
}

export type ToolCategory =
	| "desktop"
	| "developer"
	| "file-media"
	| "system"
	| "browser"
	| "audio-video"
	| "embedded"
	| "web"
	| "notebook";

export type Platform = "windows" | "linux" | "macos";

export interface ExecutorRef {
	type: "native" | "system" | "script" | "mcp" | "host-tool";
	function?: string;
	api?: string;
	runtime?: "powershell" | "python" | "nodejs";
	entry?: string;
	server?: string;
	tool?: string;
}

export interface ToolAnnotations {
	readOnlyHint?: boolean;
	destructiveHint?: boolean;
	openWorldHint?: boolean;
	idempotentHint?: boolean;
	requiresScreenCapture?: boolean;
	requiresInputControl?: boolean;
	requiresAdmin?: boolean;
}

export interface ExecutionPolicy {
	timeoutMs: number;
	cancellable: boolean;
	maxOutputBytes: number;
}

export interface ToolExecution {
	id: string;
	timestamp: string;
	sessionId: string;
	toolId: string;
	argsHash: string;
	status: "success" | "error" | "cancelled" | "timed-out" | "denied";
	durationMs: number;
	errorCode?: string;
}

export interface ToolPermission {
	toolId: string;
	decision: "allow" | "deny" | "ask";
	reason?: string;
}

export interface ExecutionResult {
	status: string;
	content: unknown[];
	metadata: { durationMs: number; exitCode: number | null };
}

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
	execute: (toolId: string, args: Record<string, unknown>) => Promise<void>;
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
			const [tools, executions, permissions] = await Promise.all([
				listTools(),
				listExecutions(),
				listPermissions(),
			]);
			set({ tools, executions, permissions, isLoading: false });
		} catch (err) {
			set({ error: String(err), isLoading: false });
		}
	},

	execute: async (toolId, args) => {
		if (!isTauriHost) return;
		set({ isExecuting: true, error: null, lastResult: null });
		try {
			const result = (await executeTool(toolId, args)) as ExecutionResult;
			set({ lastResult: result, isExecuting: false });
			await get().refreshExecutions();
		} catch (err) {
			set({ error: String(err), isExecuting: false });
		}
	},

	refreshExecutions: async () => {
		if (!isTauriHost) return;
		try {
			const executions = await listExecutions();
			set({ executions });
		} catch {
			// best-effort refresh
		}
	},

	setToolPermission: async (toolId, decision) => {
		if (!isTauriHost) return;
		await setPermission(toolId, decision);
		await get().load();
	},

	discoverMcp: async () => {
		if (!isTauriHost) return 0;
		const count = await discoverMcpTools();
		await get().load();
		return count;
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
