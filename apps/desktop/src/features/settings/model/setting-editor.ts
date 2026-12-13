import type { SettingEntry } from "../../../bridge";
import { THINKING_LABELS } from "../../../components/model-picker-model";
import { displayValue } from "./settings-model";

const THINKING_DEFAULTS = ["auto", "minimal", "low", "medium", "high", "xhigh", "max"];
const UNITS = new Map([
	["compaction.thresholdPercent", "%"],
	["retry.maxRetries", "次"],
	["read.defaultLimit", "行"],
	["tools.maxTimeout", "秒"],
]);

export function settingChoices(entry: SettingEntry): string[] | null {
	if (entry.key === "defaultThinkingLevel" && ["string", "enum"].includes(entry.kind))
		return entry.choices?.length ? entry.choices : THINKING_DEFAULTS;
	return entry.kind === "enum" && entry.choices?.length ? entry.choices : null;
}

export function optionLabel(key: string, value: string) {
	if (key === "defaultThinkingLevel" && Object.hasOwn(THINKING_LABELS, value))
		return THINKING_LABELS[value as keyof typeof THINKING_LABELS];
	return value || "未设置";
}

export function settingSummary(entry: SettingEntry) {
	if (typeof entry.value !== "number") return displayValue(entry);
	if (entry.key === "compaction.thresholdPercent" && entry.value <= 0) return "自动";
	if (entry.key === "tools.maxTimeout" && entry.value === 0) return "不限制";
	const unit = UNITS.get(entry.key);
	return unit ? [entry.value, unit].join(unit === "%" ? "" : " ") : displayValue(entry);
}

export function initialText(entry: SettingEntry) {
	if (
		entry.key === "compaction.thresholdPercent" &&
		typeof entry.value === "number" &&
		entry.value <= 0
	)
		return "";
	return String(entry.value ?? "");
}

/** Validate before calling the host, leaving unrelated engine options open-ended. */
export function numberIssue(key: string, text: string): string | null {
	const value = Number(text);
	if (!text.trim() || !Number.isFinite(value)) return "请输入有效数字。";
	if (key === "compaction.thresholdPercent")
		return value < 1 || value > 99 ? "请输入 1 到 99 之间的百分比。" : null;
	if (key === "read.defaultLimit" && (!Number.isSafeInteger(value) || value < 1))
		return "请输入至少 1 行的整数。";
	if (
		(key === "retry.maxRetries" || key === "tools.maxTimeout") &&
		(!Number.isSafeInteger(value) || value < 0)
	)
		return "请输入 0 或更大的整数。";
	return null;
}
