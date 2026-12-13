/**
 * The settings navigation: eight fixed groups, and where a runtime key belongs.
 *
 * The runtime exposes hundreds of keys; the navigation is ours. A key is placed
 * by the longest matching prefix, so a future `models.x` lands with the model
 * settings rather than falling into a catch-all, and a key nobody placed stays
 * out of the default view instead of being filed somewhere arbitrary.
 */

import type { SettingEntry } from "../../../bridge";
import { hintFor, labelFor } from "./curated";

export type SettingsGroupId =
	| "general"
	| "appearance"
	| "models"
	| "extensions"
	| "skills"
	| "assistants"
	| "permissions"
	| "diagnostics";

export interface SettingsGroup {
	id: SettingsGroupId;
	label: string;
	/** One line on what lives here, shown above the group's content. */
	summary: string;
}

/** The groups in navigation order: what people reach for first comes first. */
export const SETTINGS_GROUPS: readonly SettingsGroup[] = [
	{ id: "general", label: "常规", summary: "默认工作区、新手教程与更新" },
	{ id: "appearance", label: "外观", summary: "主题、材质、玻璃程度" },
	{ id: "models", label: "模型与连接", summary: "连接服务商，为当前任务选择模型" },
	{ id: "extensions", label: "工具扩展", summary: "能力中心、工具连接与权限范围" },
	{ id: "skills", label: "技能", summary: "已安装技能、启用状态、来源" },
	{ id: "assistants", label: "自定义助手", summary: "回复风格、自定义助手与可用工具" },
	{ id: "permissions", label: "权限", summary: "哪些操作要先问你，哪些文件可以修改" },
	{ id: "diagnostics", label: "诊断", summary: "AI 引擎状态、日志、版本" },
];

/** Prefix rules, longest match wins. */
const PLACEMENT: ReadonlyArray<{ prefix: string; group: SettingsGroupId }> = [
	{ prefix: "defaultThinkingLevel", group: "models" },
	{ prefix: "providers.", group: "models" },
	{ prefix: "compaction.", group: "models" },
	{ prefix: "retry.", group: "models" },
	{ prefix: "model", group: "models" },
	{ prefix: "read.", group: "models" },
	{ prefix: "usage.", group: "models" },
	{ prefix: "theme.", group: "appearance" },
	{ prefix: "mcp.", group: "extensions" },
	{ prefix: "skills.", group: "skills" },
	{ prefix: "task", group: "assistants" },
	{ prefix: "agent", group: "assistants" },
	{ prefix: "tools.", group: "permissions" },
	{ prefix: "bash.", group: "permissions" },
	{ prefix: "git.", group: "permissions" },
	{ prefix: "telemetry.", group: "diagnostics" },
	{ prefix: "update.", group: "general" },
];

/** The group a key belongs to, or `null` when no rule places it. */
export function groupIdOf(key: string): SettingsGroupId | null {
	let best: { group: SettingsGroupId; length: number } | null = null;
	for (const rule of PLACEMENT) {
		if (key.startsWith(rule.prefix) && (!best || rule.prefix.length > best.length)) {
			best = { group: rule.group, length: rule.prefix.length };
		}
	}
	return best?.group ?? null;
}

/** The settings of one group, in the order the runtime listed them. */
export function settingsOf(
	entries: readonly SettingEntry[],
	group: SettingsGroupId,
): SettingEntry[] {
	return entries.filter((entry) => groupIdOf(entry.key) === group);
}

/** A search hit, with the group it belongs to so the reader knows where it lives. */
export interface SettingsHit {
	/** `null` for a key no rule places; those only appear in the advanced list. */
	group: SettingsGroup | null;
	entries: SettingEntry[];
}

/**
 * Search results grouped by navigation group, in navigation order.
 *
 * Searching is the one time the groups stop being tabs: a hit has to say where
 * it lives, or the user cannot find it again once the search box is cleared.
 */
export function searchGroups(entries: readonly SettingEntry[], query: string): SettingsHit[] {
	const needle = query.trim().toLowerCase();
	if (needle.length === 0) return [];
	const matched = entries.filter((entry) =>
		[entry.key, entry.description, labelFor(entry.key), hintFor(entry.key)].some((text) =>
			text?.toLowerCase().includes(needle),
		),
	);

	const hits: SettingsHit[] = [];
	for (const group of SETTINGS_GROUPS) {
		const owned = matched.filter((entry) => groupIdOf(entry.key) === group.id);
		if (owned.length > 0) hits.push({ group, entries: owned });
	}
	const unplaced = matched.filter((entry) => groupIdOf(entry.key) === null);
	if (unplaced.length > 0) hits.push({ group: null, entries: unplaced });
	return hits;
}

const LAST_GROUP_KEY = "minds.settings.group";

/** The group the user last looked at, so reopening settings lands where they left. */
export function readLastGroup(storage: Pick<Storage, "getItem"> = localStorage): SettingsGroupId {
	try {
		const stored = storage.getItem(LAST_GROUP_KEY);
		const known = SETTINGS_GROUPS.find((group) => group.id === stored);
		return known ? known.id : "general";
	} catch {
		return "general";
	}
}

export function writeLastGroup(
	id: SettingsGroupId,
	storage: Pick<Storage, "setItem"> = localStorage,
): void {
	try {
		storage.setItem(LAST_GROUP_KEY, id);
	} catch {
		// A blocked storage must not break navigation; the group simply will not
		// be remembered.
	}
}
