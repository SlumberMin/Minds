import { invoke } from "@tauri-apps/api/core";

/** Mirror of `Status` in crates/capability (ADR-0030). */
export type CapabilityState = "installed" | "verifying" | "ready" | "failed" | "disabled";

export interface CapabilityEntry {
	id: string;
	name: string;
	kind: string;
	summary: string;
	state: CapabilityState;
	/** Which check failed and why; only for `failed`. */
	failure: string | null;
	passed: string[];
}

const STATES: readonly CapabilityState[] = [
	"installed",
	"verifying",
	"ready",
	"failed",
	"disabled",
];

function toError(error: unknown): Error {
	if (typeof error === "string") return new Error(error);
	if (error instanceof Error) return error;
	return new Error(String(error));
}

function obj(value: unknown, path: string): Record<string, unknown> {
	if (typeof value !== "object" || value === null) throw new Error(`${path}: expected an object`);
	return value as Record<string, unknown>;
}

function str(record: Record<string, unknown>, key: string, path: string): string {
	const field = record[key];
	if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
	return field;
}

export function parseCapabilities(value: unknown): CapabilityEntry[] {
	if (!Array.isArray(value)) throw new Error("capabilities: expected an array");
	return value.map((item, index) => {
		const path = `capabilities[${index}]`;
		const entry = obj(item, path);
		const manifest = obj(entry.manifest, `${path}.manifest`);
		const policy = obj(manifest.policy, `${path}.manifest.policy`);
		const status = obj(entry.status, `${path}.status`);
		const raw = str(status, "state", `${path}.status`);
		if (!STATES.includes(raw as CapabilityState))
			throw new Error(`${path}.status.state: unknown ${raw}`);
		const state = raw as CapabilityState;
		const passed = Array.isArray(status.passed)
			? status.passed.filter((p): p is string => typeof p === "string")
			: [];
		const failure =
			state === "failed" ? `${String(status.check ?? "")}：${String(status.reason ?? "")}` : null;
		return {
			id: str(manifest, "id", path),
			name: str(manifest, "name", path),
			kind: str(manifest, "kind", path),
			summary: str(policy, "summary", path),
			state,
			failure,
			passed,
		};
	});
}

async function call(command: string, args?: Record<string, unknown>): Promise<CapabilityEntry[]> {
	try {
		return parseCapabilities(await invoke<unknown>(command, args));
	} catch (error) {
		throw toError(error);
	}
}

export const capabilityList = () => call("capability_list");
export const capabilityInstall = (id: string) => call("capability_install", { id });
export const capabilityVerify = (id: string) => call("capability_verify", { id });
export const capabilitySetEnabled = (id: string, enabled: boolean) =>
	call("capability_set_enabled", { id, enabled });
