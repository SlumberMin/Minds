import { invoke } from "@tauri-apps/api/core";

/** Mirror of `Status` in crates/capability (ADR-0030). */
export type CapabilityState =
	| "not-installed"
	| "unsupported"
	| "installed"
	| "verifying"
	| "ready"
	| "failed"
	| "disabled";

export interface CapabilityEntry {
	id: string;
	name: string;
	kind: string;
	summary: string;
	state: CapabilityState;
	/** Failed check or the reason verification is unavailable. */
	failure: string | null;
	passed: string[];
}

const STATES: readonly CapabilityState[] = [
	"not-installed",
	"unsupported",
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
	if (typeof value !== "object" || value === null || Array.isArray(value))
		throw new Error(`${path}: expected an object`);
	return value as Record<string, unknown>;
}

function str(record: Record<string, unknown>, key: string, path: string): string {
	const field = record[key];
	if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
	return field;
}

function check(value: unknown): string {
	if (
		typeof value !== "string" ||
		!["installed", "tools-available", "runtime-loadable", "live-test"].includes(value)
	)
		throw new Error("能力验证项目无效");
	return value;
}

export function parseCapabilities(value: unknown): CapabilityEntry[] {
	if (!Array.isArray(value)) throw new Error("capabilities: expected an array");
	const ids = new Set<string>();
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
		const id = str(manifest, "id", path);
		if (!/^[a-z0-9-]{1,64}$/.test(id) || ids.has(id)) throw new Error("能力标识无效或重复");
		ids.add(id);
		if (state === "verifying" && !Array.isArray(status.passed)) throw new Error("缺少验证进度");
		const passed = Array.isArray(status.passed) ? status.passed.map(check) : [];
		let failure = null;
		if (state === "failed" || state === "unsupported") {
			const reason = str(status, "reason", path);
			if (!reason.trim()) throw new Error("缺少验证说明");
			failure = state === "failed" ? `${check(status.check)}：${reason}` : reason;
		}
		return {
			id,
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

function base64url(bytes: Uint8Array): string {
	return btoa(String.fromCharCode(...bytes))
		.replaceAll("+", "-")
		.replaceAll("/", "_")
		.replaceAll("=", "");
}

/** A cancel operation only ever applies to this installation attempt. */
export async function capabilityInstall(
	id: string,
	registerCancel?: (cancel: () => Promise<void>) => void,
): Promise<CapabilityEntry[]> {
	if (id !== "context7") return call("capability_install", { id });
	const requestId = crypto.randomUUID();
	let submitted = false;
	let cancelled = false;
	registerCancel?.(async () => {
		cancelled = true;
		if (submitted)
			await call("capability_install", { id, request: { action: "cancel", requestId } });
	});
	const verifier = base64url(crypto.getRandomValues(new Uint8Array(32)));
	const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier));
	if (cancelled) throw new Error("已取消 Context7 安装，可重新安装。");
	submitted = true;
	return call("capability_install", {
		id,
		request: { action: "start", requestId, verifier, challenge: base64url(new Uint8Array(hash)) },
	});
}

export async function capabilityVerify(id: string): Promise<CapabilityEntry[]> {
	const entries = await call("capability_verify", { id });
	const target = entries.find((entry) => entry.id === id);
	if (target?.state !== "ready") throw new Error(target?.failure ?? "验证步骤未全部完成。");
	return entries;
}
export const capabilitySetEnabled = (id: string, enabled: boolean) =>
	call("capability_set_enabled", { id, enabled });
