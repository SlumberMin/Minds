/**
 * The approval policy the host judges answers with (ADR-0012).
 *
 * The renderer edits the policy through these calls and reads previews back. It
 * never holds the rules an answer is judged against, and it never runs a hook:
 * both are the host's, so what the card shows is what the host will do.
 *
 * Shapes mirror `crates/runtime/src/approval.rs`.
 */
import { invoke } from "@tauri-apps/api/core";
import { type HookSpec, parseHookSpec } from "./hooks";
import { isTauriHost } from "./host";

export type PathAction = "read" | "write" | "delete";
export type PathDecision = "allow" | "ask" | "deny";
export type RuleSource = "preset" | "custom";
export type PolicyMode = "read-only" | "ask-before-write" | "yolo";

export interface PathRule {
	id: string;
	source: RuleSource;
	/** `~`-relative or absolute; `/` and `\` are both accepted. */
	path: string;
	isDirectory: boolean;
	read: PathDecision;
	write: PathDecision;
	delete: PathDecision;
}

export interface PathRuleSet {
	presetVersion: number;
	/** True once the user edited, removed or reordered a preset. */
	customized: boolean;
	rules: PathRule[];
}

export interface ApprovalPolicy {
	mode: PolicyMode;
	rules: PathRuleSet;
	hooks: HookSpec[];
}

/** What the user's table says about one path the runtime named. */
export interface PathVerdict {
	path: string;
	access: "read" | "write";
	decision: PathDecision;
	/** The rule that decided, as written in the table; null for the fallback. */
	rule: string | null;
}

export interface ApprovalPreview {
	paths: PathVerdict[];
	/** Choice ids the host would refuse; the card disables exactly these. */
	blockedChoices: string[];
}

function isDecision(value: unknown): value is PathDecision {
	return value === "allow" || value === "ask" || value === "deny";
}

function isMode(value: unknown): value is PolicyMode {
	return value === "read-only" || value === "ask-before-write" || value === "yolo";
}

/** A saved preference alone cannot say how an existing process was launched. */
export async function sessionApprovalMode(sessionId: string): Promise<PolicyMode | null> {
	if (!isTauriHost) return null;
	const snapshot = await invoke<unknown>("session_snapshot", { sessionId });
	if (
		!snapshot ||
		typeof snapshot !== "object" ||
		!("sessionId" in snapshot) ||
		snapshot.sessionId !== sessionId ||
		!("status" in snapshot) ||
		snapshot.status !== "ready" ||
		!("approvalMode" in snapshot) ||
		(snapshot.approvalMode !== null && !isMode(snapshot.approvalMode))
	) {
		throw new Error("session snapshot: invalid approval mode or session");
	}
	return snapshot.approvalMode;
}

function parseRule(value: unknown, where: string): PathRule {
	if (typeof value !== "object" || value === null) throw new Error(`${where}: expected an object`);
	const record = value as Record<string, unknown>;
	if (typeof record.id !== "string" || typeof record.path !== "string") {
		throw new Error(`${where}: invalid id or path`);
	}
	if (record.source !== "preset" && record.source !== "custom") {
		throw new Error(`${where}: invalid source`);
	}
	if (typeof record.isDirectory !== "boolean") {
		throw new Error(`${where}: invalid isDirectory`);
	}
	if (!isDecision(record.read) || !isDecision(record.write) || !isDecision(record.delete)) {
		throw new Error(`${where}: invalid decision`);
	}
	return {
		id: record.id,
		source: record.source,
		path: record.path,
		isDirectory: record.isDirectory,
		read: record.read,
		write: record.write,
		delete: record.delete,
	};
}

/**
 * The policy as the host holds it.
 *
 * All or nothing: a table with one unreadable row is refused rather than
 * partially kept, because a dropped rule is a rule that no longer protects
 * anything and the user would not be told.
 */
export function parseApprovalPolicy(value: unknown): ApprovalPolicy {
	if (typeof value !== "object" || value === null) {
		throw new Error("approval policy: expected an object");
	}
	const record = value as Record<string, unknown>;
	if (!isMode(record.mode)) {
		throw new Error("approval policy.mode: unknown mode");
	}
	const set = record.rules;
	if (typeof set !== "object" || set === null) {
		throw new Error("approval policy.rules: expected an object");
	}
	const table = set as Record<string, unknown>;
	if (!Array.isArray(table.rules)) {
		throw new Error("approval policy.rules.rules: expected an array");
	}
	if (!Array.isArray(record.hooks)) {
		throw new Error("approval policy.hooks: expected an array");
	}
	const hooks: HookSpec[] = [];
	for (const [index, entry] of record.hooks.entries()) {
		const spec = parseHookSpec(entry);
		if (!spec) throw new Error(`approval policy.hooks[${index}]: invalid hook`);
		hooks.push(spec);
	}
	return {
		mode: record.mode,
		rules: {
			presetVersion: typeof table.presetVersion === "number" ? table.presetVersion : 0,
			customized: table.customized === true,
			rules: table.rules.map((rule, index) => parseRule(rule, `approval policy.rules[${index}]`)),
		},
		hooks,
	};
}

export function parseApprovalPreview(value: unknown): ApprovalPreview {
	if (typeof value !== "object" || value === null) {
		throw new Error("approval preview: expected an object");
	}
	const record = value as Record<string, unknown>;
	if (!Array.isArray(record.paths) || !Array.isArray(record.blockedChoices)) {
		throw new Error("approval preview: expected paths and blockedChoices");
	}
	const paths = record.paths.map((entry, index): PathVerdict => {
		if (typeof entry !== "object" || entry === null) {
			throw new Error(`approval preview.paths[${index}]: expected an object`);
		}
		const item = entry as Record<string, unknown>;
		if (typeof item.path !== "string" || !isDecision(item.decision)) {
			throw new Error(`approval preview.paths[${index}]: invalid path or decision`);
		}
		if (item.access !== "read" && item.access !== "write") {
			throw new Error(`approval preview.paths[${index}]: invalid access`);
		}
		return {
			path: item.path,
			access: item.access,
			decision: item.decision,
			rule: typeof item.rule === "string" ? item.rule : null,
		};
	});
	const blockedChoices = record.blockedChoices.map((entry, index) => {
		if (typeof entry !== "string") {
			throw new Error(`approval preview.blockedChoices[${index}]: expected a string`);
		}
		return entry;
	});
	return { paths, blockedChoices };
}

/** The policy in force, or null in a browser preview where no host holds one. */
export async function approvalPolicy(): Promise<ApprovalPolicy | null> {
	if (!isTauriHost) return null;
	return parseApprovalPolicy(await invoke<unknown>("approval_policy"));
}

/** Replace the policy; the host answers with what it now holds. */
export async function setApprovalPolicy(
	policy: ApprovalPolicy,
	migrateOnly = false,
): Promise<ApprovalPolicy | null> {
	if (!isTauriHost) return null;
	return parseApprovalPolicy(
		await invoke<unknown>("set_approval_policy", { next: policy, migrateOnly }),
	);
}

/** Back to the shipped presets, keeping the user's own rules. */
export async function resetApprovalPresets(): Promise<ApprovalPolicy | null> {
	if (!isTauriHost) return null;
	return parseApprovalPolicy(await invoke<unknown>("reset_approval_presets"));
}

/**
 * What the card may show for a pending approval: the path verdicts and the
 * choices the host would refuse. Null when the host never saw this request,
 * which is the honest answer instead of a guess.
 */
export async function reviewApproval(
	sessionId: string,
	requestId: string,
): Promise<ApprovalPreview | null> {
	if (!isTauriHost) return null;
	const preview = await invoke<unknown>("review_approval", { sessionId, requestId });
	return preview === null ? null : parseApprovalPreview(preview);
}
