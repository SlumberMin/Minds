import { invoke } from "@tauri-apps/api/core";
import { isTauriHost } from "./host";
import {
	count,
	decision,
	json,
	list,
	nonempty,
	object,
	optionalText,
	parseExecution,
	parseGraph,
	parseManifest,
	parsePermission,
	parseRecipe,
	type ToolPermission,
	text,
} from "./tools-parse";
import { parseRecipeResult, parseResult } from "./tools-result";

export type {
	DependencyGraph,
	ExecutionPolicy,
	ExecutorRef,
	Platform,
	RecipeSummary,
	ToolAnnotations,
	ToolCategory,
	ToolExecution,
	ToolManifest,
	ToolPermission,
} from "./tools-parse";
export type { ExecutionResult, RecipeResult } from "./tools-result";

const PREVIEW = new Map<string, unknown>([
	["list_tools", []],
	["get_tool", null],
	["search_tools", []],
	["list_tool_executions", []],
	["list_tool_permissions", []],
	["list_recipes", []],
	["get_tool_dependency_graph", { nodes: [], edges: [] }],
]);

async function request(command: string, args?: Record<string, unknown>): Promise<unknown> {
	if (isTauriHost) return invoke<unknown>(command, args);
	if (PREVIEW.has(command)) return PREVIEW.get(command);
	throw new Error("浏览器预览不支持这个操作，请在桌面应用中使用。");
}

export function toolInputs(value: unknown): Record<string, unknown> {
	return object(json(value, "输入参数"), "输入参数");
}

export async function listTools() {
	return list(await request("list_tools"), "tools", parseManifest);
}

export async function getTool(id: string) {
	const result = await request("get_tool", { id: nonempty(id, "id") });
	return result === null ? null : parseManifest(result, "tool");
}

export async function searchTools(query: string) {
	return list(
		await request("search_tools", { query: text(query, "query") }),
		"tools",
		parseManifest,
	);
}

export async function listExecutions(limit = 100) {
	const result = await request("list_tool_executions", { limit: count(limit, "limit") });
	return list(result, "executions", parseExecution);
}

export async function listPermissions() {
	return list(await request("list_tool_permissions"), "permissions", parsePermission);
}

export async function setPermission(
	toolId: string,
	value: ToolPermission["decision"],
	reason?: string,
) {
	const result = await request("set_tool_permission", {
		toolId: nonempty(toolId, "toolId"),
		decision: decision(value, "decision"),
		reason: optionalText(reason, "reason"),
	});
	if (result !== null) throw new Error("设置工具权限返回值无效");
}

export async function executeTool(
	toolId: string,
	args: Record<string, unknown>,
	sessionId: string | null,
) {
	return parseResult(
		await request("execute_tool", {
			toolId: nonempty(toolId, "toolId"),
			args: toolInputs(args),
			sessionId: sessionId === null ? null : nonempty(sessionId, "sessionId"),
		}),
	);
}

export async function discoverMcpTools() {
	return count(await request("discover_mcp_tools"), "discovered");
}

export async function listRecipes(path?: string) {
	const result = await request("list_recipes", { path: optionalText(path, "path") });
	return list(result, "recipes", parseRecipe);
}

export async function executeRecipe(
	recipeId: string,
	inputs: Record<string, unknown>,
	sessionId: string,
) {
	return parseRecipeResult(
		await request("execute_recipe", {
			recipeId: nonempty(recipeId, "recipeId"),
			inputs: toolInputs(inputs),
			sessionId: nonempty(sessionId, "sessionId"),
		}),
	);
}

export async function reloadTools(recipesPath?: string) {
	return count(
		await request("reload_tools", { recipesPath: optionalText(recipesPath, "recipesPath") }),
		"reloaded",
	);
}

export async function generateToolDocumentation(toolId: string) {
	return text(
		await request("generate_tool_documentation", { toolId: nonempty(toolId, "toolId") }),
		"documentation",
	);
}

export async function generateAllDocumentation() {
	return text(await request("generate_all_documentation"), "documentation");
}

export async function exportToolBundle(toolIds: string[] | undefined, outputPath: string) {
	return text(
		await request("export_tool_bundle", {
			toolIds: toolIds === undefined ? undefined : list(toolIds, "toolIds", nonempty),
			outputPath: nonempty(outputPath, "outputPath"),
		}),
		"export",
	);
}

export async function importToolBundle(inputPath: string) {
	return count(
		await request("import_tool_bundle", { inputPath: nonempty(inputPath, "inputPath") }),
		"imported",
	);
}

export async function getToolDependencyGraph() {
	return parseGraph(await request("get_tool_dependency_graph"));
}
