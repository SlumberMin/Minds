import { invoke } from "@tauri-apps/api/core";
import { asArrayField, asRecord, asStringArrayField, asStringField } from "./parse";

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
	const record = asRecord(value, "agents snapshot");
	const agents = asArrayField(record, "agents", "agents snapshot");
	const disabled = asArrayField(record, "disabled", "agents snapshot");
	const warnings = record.warnings;

	return {
		agents: agents.map((item, index) => {
			const entry = asRecord(item, `agents[${index}]`);
			const path = `agents[${index}]`;
			return {
				name: asStringField(entry, "name", path),
				description: asStringField(entry, "description", path),
				source: asStringField(entry, "source", path),
				filePath: asStringField(entry, "filePath", path),
				tools: asStringArrayField(entry, "tools", path),
				model: asStringArrayField(entry, "model", path),
				spawns: asStringArrayField(entry, "spawns", path),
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
