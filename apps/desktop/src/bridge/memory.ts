import { invoke } from "@tauri-apps/api/core";
import { asBooleanField, asNumberField, asRecord, asStringField } from "./parse";

export interface Memory {
	id: string;
	title: string;
	body: string;
	invalid: boolean;
}

export interface MemoryHit {
	memory: Memory;
	score: number;
}

export type MemoryOp =
	| { op: "add"; id: string }
	| { op: "update"; id: string }
	| { op: "invalidate"; id: string }
	| { op: "noop" };

const record = asRecord;
const text = asStringField;

export function parseMemory(value: unknown, path = "memory"): Memory {
	const item = record(value, path);
	return {
		id: text(item, "id", path),
		title: text(item, "title", path),
		body: text(item, "body", path),
		invalid: asBooleanField(item, "invalid", path),
	};
}

export function parseMemories(value: unknown): Memory[] {
	if (!Array.isArray(value)) throw new Error("memories: expected an array");
	return value.map((entry, index) => parseMemory(entry, `memories[${index}]`));
}

export function parseMemoryHits(value: unknown): MemoryHit[] {
	if (!Array.isArray(value)) throw new Error("memory hits: expected an array");
	return value.map((entry, index) => {
		const item = record(entry, `memory hits[${index}]`);
		return {
			memory: parseMemory(item.memory, `memory hits[${index}].memory`),
			score: asNumberField(item, "score", "memory hit"),
		};
	});
}

export function parseMemoryOp(value: unknown): MemoryOp {
	const item = record(value, "memory op");
	const op = text(item, "op", "memory op");
	if (op === "noop") return { op };
	if (op === "add" || op === "update" || op === "invalidate") {
		return { op, id: text(item, "id", "memory op") };
	}
	throw new Error(`memory op.op: unknown value ${op}`);
}

export async function listMemories(workspaceId: string | null): Promise<Memory[]> {
	return parseMemories(await invoke<unknown>("list_memories", { workspaceId }));
}

export async function searchMemories(
	workspaceId: string | null,
	query: string,
	limit?: number,
): Promise<MemoryHit[]> {
	return parseMemoryHits(await invoke<unknown>("search_memories", { workspaceId, query, limit }));
}

export async function upsertMemory(
	workspaceId: string | null,
	draft: { id?: string; title: string; body: string; invalidate?: boolean },
): Promise<MemoryOp> {
	return parseMemoryOp(
		await invoke<unknown>("upsert_memory", {
			workspaceId,
			id: draft.id ?? null,
			title: draft.title,
			body: draft.body,
			invalidate: draft.invalidate ?? false,
		}),
	);
}

export async function memorySessionOverrideEnabled(
	sessionId: string,
	requestId: string,
): Promise<boolean> {
	const enabled = await invoke<unknown>("memory_session_override_enabled", {
		sessionId,
		requestId,
	});
	if (typeof enabled !== "boolean") throw new Error("未知的记忆确认状态");
	return enabled;
}

export async function memorySetSessionOverride(
	sessionId: string,
	requestId: string,
	enabled: boolean,
): Promise<void> {
	await invoke("memory_set_session_override", { sessionId, requestId, enabled });
}
