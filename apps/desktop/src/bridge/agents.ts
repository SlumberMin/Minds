import { invoke } from "@tauri-apps/api/core";

/** Mirror of `AgentSummary` in crates/runtime-omp/src/agents.rs. */
export interface AgentSummary {
	name: string;
	description: string;
	source: string;
	filePath: string;
	tools: string[];
	model: string[];
	spawns: string[];
}

/** Mirror of `AgentsSnapshot`. */
export interface AgentsSnapshot {
	agents: AgentSummary[];
	disabled: string[];
	warnings: string[];
}

/** Parse only the fields we render. Unknown runtime fields are ignored. */
export function parseAgentsSnapshot(value: unknown): AgentsSnapshot {
	if (typeof value !== "object" || value === null) {
		throw new Error("agents snapshot: expected an object");
	}
	const record = value as Record<string, unknown>;
	const agents = record.agents;
	const disabled = record.disabled;
	const warnings = record.warnings;
	if (!Array.isArray(agents)) throw new Error("agents snapshot.agents: expected an array");
	if (!Array.isArray(disabled)) throw new Error("agents snapshot.disabled: expected an array");

	const text = (field: Record<string, unknown>, key: string, path: string): string => {
		const fieldValue = field[key];
		if (typeof fieldValue !== "string") throw new Error(`${path}.${key}: expected a string`);
		return fieldValue;
	};
	const strings = (field: Record<string, unknown>, key: string, path: string): string[] => {
		const fieldValue = field[key];
		if (fieldValue === undefined) return [];
		if (!Array.isArray(fieldValue)) throw new Error(`${path}.${key}: expected an array`);
		return fieldValue.map((item, index) => {
			if (typeof item !== "string") throw new Error(`${path}.${key}[${index}]: expected a string`);
			return item;
		});
	};

	return {
		agents: agents.map((item, index) => {
			if (typeof item !== "object" || item === null) {
				throw new Error(`agents[${index}]: expected an object`);
			}
			const entry = item as Record<string, unknown>;
			const path = `agents[${index}]`;
			return {
				name: text(entry, "name", path),
				description: text(entry, "description", path),
				source: text(entry, "source", path),
				filePath: text(entry, "filePath", path),
				tools: strings(entry, "tools", path),
				model: strings(entry, "model", path),
				spawns: strings(entry, "spawns", path),
			};
		}),
		disabled: disabled.map((item, index) => {
			if (typeof item !== "string") throw new Error(`disabled[${index}]: expected a string`);
			return item;
		}),
		warnings: Array.isArray(warnings)
			? warnings.map((item, index) => {
					if (typeof item !== "string") throw new Error(`warnings[${index}]: expected a string`);
					return item;
				})
			: [],
	};
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

/** Discover agent definitions in the given workspace (or user scope). */
export async function agentsSnapshot(workspaceId: string | null): Promise<AgentsSnapshot> {
	try {
		return parseAgentsSnapshot(await invoke<unknown>("agents_snapshot", { workspaceId }));
	} catch (error) {
		throw toError(error);
	}
}

/** Replace the complete disabled list; OMP's config command writes it. */
export async function agentsSetDisabled(names: string[]): Promise<void> {
	try {
		await invoke("agents_set_disabled", { names });
	} catch (error) {
		throw toError(error);
	}
}
