import { invoke } from "@tauri-apps/api/core";
import { asRecord, asStringField } from "./parse";

export interface CheckPreset {
	id: string;
	label: string;
}

export type CheckStatus = "passed" | "failed" | "timed-out" | "not-started";

export interface CheckResult {
	id: string;
	status: CheckStatus;
	exitCode: number | null;
	durationMs: number;
	output: string;
}

const STATUSES: readonly CheckStatus[] = ["passed", "failed", "timed-out", "not-started"];

const record = asRecord;
const text = asStringField;

export function parseCheckPresets(value: unknown): CheckPreset[] {
	if (!Array.isArray(value)) throw new Error("check presets: expected an array");
	return value.map((entry, index) => {
		const item = record(entry, `check presets[${index}]`);
		return { id: text(item, "id", "preset"), label: text(item, "label", "preset") };
	});
}

export function parseCheckResult(value: unknown): CheckResult {
	const item = record(value, "check result");
	const status = text(item, "status", "check result");
	if (!STATUSES.includes(status as CheckStatus)) {
		throw new Error(`check result.status: unknown value ${status}`);
	}
	const exitCode = item.exitCode;
	if (exitCode !== null && typeof exitCode !== "number") {
		throw new Error("check result.exitCode: expected a number or null");
	}
	const durationMs = item.durationMs;
	if (typeof durationMs !== "number") throw new Error("check result.durationMs: expected a number");
	return {
		id: text(item, "id", "check result"),
		status: status as CheckStatus,
		exitCode,
		durationMs,
		output: text(item, "output", "check result"),
	};
}

export async function listProjectChecks(workspaceId: string): Promise<CheckPreset[]> {
	return parseCheckPresets(await invoke<unknown>("list_project_checks", { workspaceId }));
}

export async function runProjectCheck(workspaceId: string, checkId: string): Promise<CheckResult> {
	return parseCheckResult(await invoke<unknown>("run_project_check", { workspaceId, checkId }));
}
