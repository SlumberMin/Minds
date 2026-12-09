/**
 * Editing the user's path rule table.
 *
 * The table itself lives in the host (ADR-0012): what a rule means — how a path
 * matches, which rule wins, how the mode combines with a decision — is decided
 * there, so this module only rearranges rows and never judges a path.
 *
 * `customized` is kept because the host needs it: a user who edited, removed or
 * reordered a preset owns the presets from then on, and a newer app must not
 * replace them.
 */
import type { PathAction, PathDecision, PathRule, PathRuleSet } from "../../../bridge";

export const DECISION_LABEL: Record<PathDecision, string> = {
	allow: "允许",
	ask: "询问",
	deny: "拒绝",
};
export const ACTION_LABEL: Record<PathAction, string> = { read: "读", write: "写", delete: "删" };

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
	const rules = set.rules.map((rule) => {
		if (rule.id !== id) return rule;
		if (rule.source === "preset") touchedPreset = true;
		return { ...rule, ...patch };
	});
	return { ...set, rules, customized: set.customized || touchedPreset };
}

export function removeRule(set: PathRuleSet, id: string): PathRuleSet {
	const target = set.rules.find((rule) => rule.id === id);
	return {
		...set,
		rules: set.rules.filter((rule) => rule.id !== id),
		customized: set.customized || target?.source === "preset",
	};
}

export function moveRule(set: PathRuleSet, id: string, delta: -1 | 1): PathRuleSet {
	const from = set.rules.findIndex((rule) => rule.id === id);
	const to = from + delta;
	if (from < 0 || to < 0 || to >= set.rules.length) return set;
	const rules = [...set.rules];
	const moved = rules[from];
	const other = rules[to];
	if (moved === undefined || other === undefined) return set;
	rules[from] = other;
	rules[to] = moved;
	return { ...set, rules, customized: true };
}
