import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { isTauriHost } from "../../../bridge/host";
import type { ToolExecution, ToolManifest, ToolPermission } from "../model/tools-store";

/** Read-only commands answer with empty data in the browser preview. */
const PREVIEW_EMPTY: Record<string, unknown> = {
	list_tools: [],
	get_tool: null,
	search_tools: [],
	list_tool_executions: [],
	list_tool_permissions: [],
	list_recipes: [],
	get_tool_dependency_graph: { nodes: [], edges: [] },
};

/**
 * Guarded invoke: outside the Tauri shell there is no IPC, so reads return
 * empty data and writes fail with a readable message instead of a TypeError.
 */
function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
	if (isTauriHost) return tauriInvoke<T>(command, args);
	if (command in PREVIEW_EMPTY) return Promise.resolve(PREVIEW_EMPTY[command] as T);
	return Promise.reject(new Error("浏览器预览不支持这个操作，请在桌面应用中使用。"));
}

export async function listTools(): Promise<ToolManifest[]> {
	return invoke("list_tools");
}

export async function getTool(id: string): Promise<ToolManifest | null> {
	return invoke("get_tool", { id });
}

export async function searchTools(query: string): Promise<ToolManifest[]> {
	return invoke("search_tools", { query });
}

export async function listExecutions(limit: number = 100): Promise<ToolExecution[]> {
	return invoke("list_tool_executions", { limit });
}

export async function listPermissions(): Promise<ToolPermission[]> {
	return invoke("list_tool_permissions");
}

export async function setPermission(
	toolId: string,
	decision: "allow" | "deny" | "ask",
	reason?: string,
): Promise<void> {
	return invoke("set_tool_permission", { toolId, decision, reason });
}

export async function executeTool(toolId: string, args: Record<string, unknown>): Promise<unknown> {
	return invoke("execute_tool", { toolId, args });
}

export async function discoverMcpTools(): Promise<number> {
	return invoke("discover_mcp_tools");
}

export interface RecipeSummary {
	id: string;
	name: string;
	description: string;
	version: string;
	stepCount: number;
}

export async function listRecipes(path?: string): Promise<RecipeSummary[]> {
	return invoke("list_recipes", { path });
}

export async function executeRecipe(
	path: string,
	inputs: Record<string, unknown>,
): Promise<unknown> {
	return invoke("execute_recipe", { path, inputs });
}

export async function reloadTools(recipesPath?: string): Promise<number> {
	return invoke("reload_tools", { recipesPath });
}

export async function generateToolDocumentation(toolId: string): Promise<string> {
	return invoke("generate_tool_documentation", { toolId });
}

export async function generateAllDocumentation(): Promise<string> {
	return invoke("generate_all_documentation");
}

export async function exportToolBundle(toolIds?: string[], outputPath?: string): Promise<string> {
	return invoke("export_tool_bundle", { toolIds, outputPath });
}

export async function importToolBundle(inputPath: string): Promise<number> {
	return invoke("import_tool_bundle", { inputPath });
}

export interface DependencyGraph {
	nodes: { id: string; name: string; category: string }[];
	edges: { from: string; to: string }[];
}

export async function getToolDependencyGraph(): Promise<DependencyGraph> {
	return invoke("get_tool_dependency_graph");
}
