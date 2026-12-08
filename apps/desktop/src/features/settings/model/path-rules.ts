/**
 * Path-level read / write / delete rules (migration plan 4.8, research 07 C1).
 *
 * Borrowed from WorkBuddy's `sandbox.orderedRules.file`: every rule names a
 * path (file or directory) and gives each of the three actions its own
 * decision, so "reading ~/.ssh/config is fine, changing it needs a click" can
 * be said directly instead of being squeezed into one allow/deny bit.
 *
 * Semantics:
 * - rules are evaluated **in order**, the first match wins;
 * - a file rule matches that exact path, a directory rule matches the
 *   directory and everything under it;
 * - `source` separates shipped presets from the user's own rules, so a preset
 *   upgrade can replace presets without touching user rules;
 * - when nothing matches, the fallback is read allow / write ask / delete ask.
 *
 * This module is the model only. OMP still decides approvals per tool tier;
 * until the runtime can be told about paths, the table is what the user sees
 * and what Minds' own approval UI consults — see `effectiveDecision`.
 */
import type { ApprovalMode } from "../../setup/model/wizard-state";

export type PathAction = "read" | "write" | "delete";
export type PathDecision = "allow" | "ask" | "deny";
export type RuleSource = "preset" | "custom";

export interface PathRule {
	id: string;
	source: RuleSource;
	/** `~`-relative or absolute; `/` or `\` separators both accepted. */
	path: string;
	isDirectory: boolean;
	read: PathDecision;
	write: PathDecision;
	delete: PathDecision;
}

export interface PathRuleSet {
	presetVersion: number;
	/** True once the user has edited, removed or reordered a preset. */
	customized: boolean;
	rules: PathRule[];
}

export interface MatchOptions {
	/** Home directory used to expand `~`. */
	home: string;
	/** Windows paths compare case-insensitively. */
	caseInsensitive?: boolean;
}

export interface Evaluation {
	decision: PathDecision;
	/** The rule that decided, or null for the fallback. */
	rule: PathRule | null;
}

export const FALLBACK: Record<PathAction, PathDecision> = {
	read: "allow",
	write: "ask",
	delete: "ask",
};

export const PRESET_VERSION = 1;

/** Shipped presets: credentials and shell/profile files most worth guarding. */
export const PRESET_RULES: readonly PathRule[] = [
	preset("ssh-pub", "~/.ssh/*.pub", false, "allow", "ask", "ask"),
	preset("ssh-config", "~/.ssh/config", false, "allow", "ask", "ask"),
	preset("ssh", "~/.ssh/", true, "ask", "ask", "deny"),
	preset("gnupg", "~/.gnupg/", true, "ask", "ask", "deny"),
	preset("aws", "~/.aws/", true, "ask", "ask", "deny"),
	preset("kube", "~/.kube/", true, "ask", "ask", "deny"),
	preset("git-credentials", "~/.git-credentials", false, "ask", "ask", "deny"),
	preset("npmrc", "~/.npmrc", false, "ask", "ask", "ask"),
	preset("bashrc", "~/.bashrc", false, "allow", "ask", "ask"),
	preset("zshrc", "~/.zshrc", false, "allow", "ask", "ask"),
	preset("ps-profile", "~/Documents/PowerShell/", true, "allow", "ask", "ask"),
];

function preset(
	id: string,
	path: string,
	isDirectory: boolean,
	read: PathDecision,
	write: PathDecision,
	del: PathDecision,
): PathRule {
	return { id: `file-preset-${id}`, source: "preset", path, isDirectory, read, write, delete: del };
}

export function defaultRuleSet(): PathRuleSet {
	return {
		presetVersion: PRESET_VERSION,
		customized: false,
		rules: PRESET_RULES.map((r) => ({ ...r })),
	};
}

/** Expand `~`, unify separators, drop trailing `/`, optionally lowercase. */
export function normalizePath(path: string, opts: MatchOptions): string {
	let p = path.trim().replace(/\\/g, "/");
	if (p === "~" || p.startsWith("~/"))
		p = opts.home.replace(/\\/g, "/").replace(/\/+$/, "") + p.slice(1);
	p = p.replace(/\/{2,}/g, "/");
	if (p.length > 1 && p.endsWith("/") && !/^[A-Za-z]:\/$/.test(p)) p = p.slice(0, -1);
	return opts.caseInsensitive ? p.toLowerCase() : p;
}

/** `*` matches within one segment; nothing else is special. */
function globToRegExp(pattern: string, caseInsensitive: boolean): RegExp {
	const body = pattern
		.split("*")
		.map((s) => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&"))
		.join("[^/]*");
	return new RegExp(`^${body}$`, caseInsensitive ? "i" : "");
}

export function ruleMatches(rule: PathRule, target: string, opts: MatchOptions): boolean {
	const t = normalizePath(target, opts);
	const r = normalizePath(rule.path, opts);
	if (rule.isDirectory) return t === r || t.startsWith(`${r}/`);
	if (r.includes("*")) return globToRegExp(r, opts.caseInsensitive ?? false).test(t);
	return t === r;
}

/** First matching rule decides; otherwise the fallback. */
export function evaluate(
	set: PathRuleSet,
	target: string,
	action: PathAction,
	opts: MatchOptions,
): Evaluation {
	for (const rule of set.rules) {
		if (ruleMatches(rule, target, opts)) return { decision: rule[action], rule };
	}
	return { decision: FALLBACK[action], rule: null };
}

/**
 * Combine the path decision with the global approval mode.
 *
 * - `deny` always wins: a rule saying no is never loosened by the mode;
 * - read-only mode turns any write/delete into `deny`;
 * - yolo turns `ask` into `allow` — the runtime would not ask anyway, so
 *   showing "ask" would be a promise the app cannot keep.
 */
export function effectiveDecision(
	mode: ApprovalMode,
	action: PathAction,
	decision: PathDecision,
): PathDecision {
	if (decision === "deny") return "deny";
	if (mode === "read-only" && action !== "read") return "deny";
	if (mode === "yolo" && decision === "ask") return "allow";
	return decision;
}

/** Replace presets with a newer shipped list, keeping user rules ahead of them. */
export function upgradePresets(
	set: PathRuleSet,
	presets: readonly PathRule[],
	version: number,
): PathRuleSet {
	if (version <= set.presetVersion) return set;
	// A user who edited presets owns them now; only bump the version.
	if (set.customized) return { ...set, presetVersion: version };
	const custom = set.rules.filter((r) => r.source === "custom");
	return {
		presetVersion: version,
		customized: false,
		rules: [...custom, ...presets.map((r) => ({ ...r }))],
	};
}

/** User rules go first so they override presets. */
export function addCustomRule(
	set: PathRuleSet,
	rule: Omit<PathRule, "id" | "source">,
	id: string,
): PathRuleSet {
	return { ...set, rules: [{ ...rule, id: `file-custom-${id}`, source: "custom" }, ...set.rules] };
}

export function updateRule(
	set: PathRuleSet,
	id: string,
	patch: Partial<Omit<PathRule, "id" | "source">>,
): PathRuleSet {
	let touchedPreset = false;
	const rules = set.rules.map((r) => {
		if (r.id !== id) return r;
		if (r.source === "preset") touchedPreset = true;
		return { ...r, ...patch };
	});
	return { ...set, rules, customized: set.customized || touchedPreset };
}

export function removeRule(set: PathRuleSet, id: string): PathRuleSet {
	const target = set.rules.find((r) => r.id === id);
	return {
		...set,
		rules: set.rules.filter((r) => r.id !== id),
		customized: set.customized || target?.source === "preset",
	};
}

export function moveRule(set: PathRuleSet, id: string, delta: -1 | 1): PathRuleSet {
	const i = set.rules.findIndex((r) => r.id === id);
	const j = i + delta;
	if (i < 0 || j < 0 || j >= set.rules.length) return set;
	const rules = [...set.rules];
	const moved = rules[i];
	const other = rules[j];
	if (moved === undefined || other === undefined) return set;
	rules[i] = other;
	rules[j] = moved;
	return { ...set, rules, customized: true };
}

/** Back to shipped presets; user rules are kept. */
export function resetPresets(set: PathRuleSet): PathRuleSet {
	const custom = set.rules.filter((r) => r.source === "custom");
	return {
		presetVersion: PRESET_VERSION,
		customized: false,
		rules: [...custom, ...PRESET_RULES.map((r) => ({ ...r }))],
	};
}

export const DECISION_LABEL: Record<PathDecision, string> = {
	allow: "允许",
	ask: "询问",
	deny: "拒绝",
};
export const ACTION_LABEL: Record<PathAction, string> = { read: "读", write: "写", delete: "删" };
