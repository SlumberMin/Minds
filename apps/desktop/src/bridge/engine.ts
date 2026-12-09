/**
 * The engine's own answer to "what can this machine do right now".
 *
 * One entry point rather than three: the header dot used to ask whether a
 * binary exists, the wizard asked the user to say whether a provider was
 * configured, and a session asked whether a model answered. They could
 * disagree, and a user could be told the engine was ready while the wizard
 * still offered to install one.
 */
import { invoke } from "@tauri-apps/api/core";

export type EngineState = "missing" | "version-mismatch" | "ready";

export interface EngineStatus {
	state: EngineState;
	path: string | null;
	version: string | null;
	source: string | null;
	/** The pinned range from `runtime.lock`, as text a person can read. */
	expected: string;
	modelCount: number;
	providerCount: number;
}

const STATES: readonly EngineState[] = ["missing", "version-mismatch", "ready"];

function asObject(value: unknown, path: string): Record<string, unknown> {
	if (typeof value !== "object" || value === null || Array.isArray(value)) {
		throw new Error(`${path}: expected an object`);
	}
	return value as Record<string, unknown>;
}

function asString(record: Record<string, unknown>, key: string, path: string): string {
	const field = record[key];
	if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
	return field;
}

function asNullableString(
	record: Record<string, unknown>,
	key: string,
	path: string,
): string | null {
	const field = record[key];
	if (field === null || field === undefined) return null;
	if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string or null`);
	return field;
}

function asCount(record: Record<string, unknown>, key: string, path: string): number {
	const field = record[key];
	if (typeof field !== "number" || !Number.isFinite(field) || field < 0) {
		throw new Error(`${path}.${key}: expected a non-negative number`);
	}
	return field;
}

/** Parse what the host reported; every field is checked, nothing is cast. */
export function parseEngineStatus(value: unknown, path = "engine status"): EngineStatus {
	const record = asObject(value, path);
	const state = asString(record, "state", path);
	if (!STATES.includes(state as EngineState)) {
		throw new Error(`${path}.state: expected one of ${STATES.join(" | ")}`);
	}
	return {
		state: state as EngineState,
		path: asNullableString(record, "path", path),
		version: asNullableString(record, "version", path),
		source: asNullableString(record, "source", path),
		expected: asString(record, "expected", path),
		modelCount: asCount(record, "modelCount", path),
		providerCount: asCount(record, "providerCount", path),
	};
}

/** What the engine can do right now. */
export async function engineStatus(): Promise<EngineStatus> {
	return parseEngineStatus(await invoke<unknown>("engine_status"));
}

/** The same answer, after looking at the machine again. */
export async function redetectEngine(): Promise<EngineStatus> {
	return parseEngineStatus(await invoke<unknown>("redetect_engine"));
}
