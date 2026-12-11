import { invoke } from "@tauri-apps/api/core";
import type { ToolExecution, ToolManifest, ToolPermission } from "../model/tools-store";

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
