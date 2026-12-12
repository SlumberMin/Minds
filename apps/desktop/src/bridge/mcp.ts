import { invoke } from "@tauri-apps/api/core";
import { asArrayField, asRecord, asStringField } from "./parse";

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

function parseServer(value: unknown, path: string): McpServer {
	const record = asRecord(value, path);
	return {
		name: asStringField(record, "name", path),
		transport: asStringField(record, "transport", path),
		target: asStringField(record, "target", path),
		enabled: record.enabled === true,
	};
}

function parseSnapshot(value: unknown): McpSnapshot {
	const record = asRecord(value, "mcp snapshot");
	const servers = asArrayField(record, "servers", "mcp snapshot");
	return {
		servers: servers.map((server, index) => parseServer(server, `servers[${index}]`)),
		path: asStringField(record, "path", "mcp snapshot"),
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
