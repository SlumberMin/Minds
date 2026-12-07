import { invoke } from "@tauri-apps/api/core";

/** Mirror of `McpServer` in crates/runtime-omp/src/mcp.rs. */
export interface McpServer {
	name: string;
	transport: string;
	target: string;
	enabled: boolean;
}

/** Mirror of `McpSnapshot`. */
export interface McpSnapshot {
	servers: McpServer[];
	path: string;
	exists: boolean;
}

/** What the renderer sends for add / edit. */
export interface McpServerInput {
	name: string;
	transport: string;
	target: string;
	args: string[];
	env: [string, string][];
	headers: [string, string][];
	timeoutMs: number | null;
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

function asObject(value: unknown, path: string): Record<string, unknown> {
	if (typeof value !== "object" || value === null) {
		throw new Error(`${path}: expected an object`);
	}
	return value as Record<string, unknown>;
}

function asString(record: Record<string, unknown>, key: string, path: string): string {
	const field = record[key];
	if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
	return field;
}

function parseServer(value: unknown, path: string): McpServer {
	const record = asObject(value, path);
	return {
		name: asString(record, "name", path),
		transport: asString(record, "transport", path),
		target: asString(record, "target", path),
		enabled: record.enabled === true,
	};
}

function parseSnapshot(value: unknown): McpSnapshot {
	const record = asObject(value, "mcp snapshot");
	const servers = record.servers;
	if (!Array.isArray(servers)) throw new Error("mcp snapshot.servers: expected an array");
	if (typeof record.path !== "string") throw new Error("mcp snapshot.path: expected a string");
	return {
		servers: servers.map((server, index) => parseServer(server, `servers[${index}]`)),
		path: record.path,
		exists: record.exists === true,
	};
}

/** The user-level MCP servers, read straight from `~/.omp/agent/mcp.json`. */
export async function mcpSnapshot(): Promise<McpSnapshot> {
	try {
		return parseSnapshot(await invoke<unknown>("mcp_snapshot"));
	} catch (error) {
		throw toError(error);
	}
}

/** Add or replace one server. The shell merges it into the existing document. */
export async function mcpUpsertServer(input: McpServerInput): Promise<McpSnapshot> {
	try {
		return parseSnapshot(await invoke<unknown>("mcp_upsert_server", { input }));
	} catch (error) {
		throw toError(error);
	}
}

/** Remove a server and every allow/deny entry referring to it. */
export async function mcpRemoveServer(name: string): Promise<McpSnapshot> {
	try {
		return parseSnapshot(await invoke<unknown>("mcp_remove_server", { name }));
	} catch (error) {
		throw toError(error);
	}
}

/** Flip a server's enabled flag through OMP's allow/deny lists. */
export async function mcpSetEnabled(name: string, enabled: boolean): Promise<McpSnapshot> {
	try {
		return parseSnapshot(await invoke<unknown>("mcp_set_enabled", { name, enabled }));
	} catch (error) {
		throw toError(error);
	}
}
