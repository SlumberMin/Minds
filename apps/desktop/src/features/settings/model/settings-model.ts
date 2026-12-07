/**
 * Turning the runtime's flat settings list into something a person can scan.
 *
 * The schema is runtime-owned and there are hundreds of keys, so nothing here
 * hard-codes which ones exist. What it does decide is presentation: which group
 * a key belongs to, how its value reads, and whether the UI may edit it.
 */
import type { ModelEntry, SettingEntry } from "../../../bridge";

/** Groups, in display order, with the prefix that assigns a key to each. */
const GROUPS: ReadonlyArray<{ id: string; label: string; prefix: string }> = [
	{ id: "model", label: "模型", prefix: "model" },
	{ id: "providers", label: "Provider", prefix: "providers." },
	{ id: "tools", label: "工具与审批", prefix: "tools." },
	{ id: "bash", label: "工具与审批", prefix: "bash." },
	{ id: "git", label: "工具与审批", prefix: "git." },
	{ id: "skills", label: "工具与审批", prefix: "skills." },
	{ id: "mcp", label: "工具与审批", prefix: "mcp." },
	{ id: "compaction", label: "上下文压缩", prefix: "compaction." },
	{ id: "retry", label: "可靠性与重试", prefix: "retry." },
	{ id: "read", label: "读取与上下文", prefix: "read." },
	{ id: "theme", label: "外观", prefix: "theme." },
	{ id: "tasks", label: "任务", prefix: "task" },
	{ id: "usage", label: "用量", prefix: "usage." },
	{ id: "telemetry", label: "诊断与遥测", prefix: "telemetry." },
	{ id: "update", label: "更新", prefix: "update." },
];

/** A key with no matching prefix, or one needing a closer look. */
export const OTHER_GROUP = "其他";

/** The group a setting belongs to, by longest matching prefix. */
export function groupOf(key: string): string {
	let best: { label: string; length: number } | null = null;
	for (const group of GROUPS) {
		if (key.startsWith(group.prefix) && (!best || group.prefix.length > best.length)) {
			best = { label: group.label, length: group.prefix.length };
		}
	}
	return best?.label ?? OTHER_GROUP;
}

/** Stable order for the groups: the declared ones first, then the rest. */
export function groupOrder(label: string): number {
	const index = GROUPS.findIndex((group) => group.label === label);
	return index === -1 ? GROUPS.length : index;
}

/**
 * A value as the list shows it.
 *
 * Arrays and records are collapsed: a settings row is a glance, and a
 * twenty-item list in a row would push every other setting off screen.
 */
export function displayValue(entry: SettingEntry): string {
	const value = entry.value;
	if (value === null || value === undefined) return "未设置";
	if (typeof value === "boolean") return value ? "开" : "关";
	if (typeof value === "number") return String(value);
	if (typeof value === "string") return value.length > 0 ? value : "空";
	if (Array.isArray(value)) return value.length === 0 ? "空" : `${value.length} 项`;
	if (typeof value === "object") {
		const keys = Object.keys(value as Record<string, unknown>);
		return keys.length === 0 ? "空" : `${keys.length} 个键`;
	}
	return String(value);
}

/**
 * Whether the UI can offer a control for this setting.
 *
 * Only scalars: an array or record needs a real editor with add/remove, and
 * pretending a text box can round-trip JSON would be a way to corrupt it.
 */
export function editorFor(entry: SettingEntry): "boolean" | "enum" | "number" | "text" | null {
	if (entry.kind === "boolean") return "boolean";
	// An enum whose options could not be recovered falls back to a text field:
	// inventing a dropdown from a guessed list would offer values that mean
	// nothing.
	if (entry.kind === "enum") {
		return entry.choices && entry.choices.length > 0 ? "enum" : "text";
	}
	if (entry.kind === "number") return "number";
	if (entry.kind === "string") return "text";
	return null;
}

/** Case-insensitive search over key and description. */
export function filterSettings(entries: SettingEntry[], query: string): SettingEntry[] {
	const needle = query.trim().toLowerCase();
	if (needle.length === 0) return entries;
	return entries.filter(
		(entry) =>
			entry.key.toLowerCase().includes(needle) || entry.description.toLowerCase().includes(needle),
	);
}

/** Bucket entries into ordered groups, dropping empty ones. */
export function groupSettings(
	entries: SettingEntry[],
): Array<{ label: string; entries: SettingEntry[] }> {
	const buckets = new Map<string, SettingEntry[]>();
	for (const entry of entries) {
		const label = groupOf(entry.key);
		const bucket = buckets.get(label);
		if (bucket) bucket.push(entry);
		else buckets.set(label, [entry]);
	}
	return [...buckets.entries()]
		.map(([label, items]) => ({ label, entries: items }))
		.sort((left, right) => {
			const byGroup = groupOrder(left.label) - groupOrder(right.label);
			return byGroup !== 0 ? byGroup : left.label.localeCompare(right.label);
		});
}

/** `1.0M` / `384k` — context sizes read better abbreviated. */
export function formatTokens(count: number | null): string {
	if (count === null) return "—";
	if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`;
	if (count >= 1_000) return `${Math.round(count / 1_000)}k`;
	return String(count);
}

/** Group models by provider, keeping the catalog's order. */
export function modelsByProvider(models: ModelEntry[]): Array<{
	provider: string;
	models: ModelEntry[];
}> {
	const buckets = new Map<string, ModelEntry[]>();
	for (const model of models) {
		const bucket = buckets.get(model.provider);
		if (bucket) bucket.push(model);
		else buckets.set(model.provider, [model]);
	}
	return [...buckets.entries()].map(([provider, items]) => ({ provider, models: items }));
}
