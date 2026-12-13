/** Pure helpers for the header model picker. */
import type { ThinkingLevel } from "@minds/runtime-contract";
import type { ModelEntry } from "../bridge";

export interface CurrentModel {
	provider: string;
	modelId: string;
	modelName: string;
}

/** How each selector reads to a person; the ids stay as the runtime names them. */
export const THINKING_LABELS: Record<ThinkingLevel, string> = {
	auto: "自动",
	off: "关闭",
	minimal: "极少",
	low: "低",
	medium: "中",
	high: "高",
	xhigh: "极高",
	persistent: "持续",
	max: "最大",
};

/** Match the fields a person would actually type: name, id, selector, provider. */
export function filterModels(models: ModelEntry[], query: string): ModelEntry[] {
	const needle = query.trim().toLowerCase();
	if (needle === "") return models;
	return models.filter(
		(model) =>
			model.name.toLowerCase().includes(needle) ||
			model.id.toLowerCase().includes(needle) ||
			model.selector.toLowerCase().includes(needle) ||
			model.provider.toLowerCase().includes(needle),
	);
}

/** Group without sorting: the catalog already carries the user's ranking. */
export function groupModels(
	models: ModelEntry[],
): Array<{ provider: string; models: ModelEntry[] }> {
	const buckets = new Map<string, ModelEntry[]>();
	for (const model of models) {
		const bucket = buckets.get(model.provider);
		if (bucket) bucket.push(model);
		else buckets.set(model.provider, [model]);
	}
	return [...buckets.entries()].map(([provider, items]) => ({ provider, models: items }));
}

/** The runtime reports ids, not the UI selector, so compare those directly. */
export function isCurrent(current: CurrentModel | null, model: ModelEntry): boolean {
	return current !== null && current.provider === model.provider && current.modelId === model.id;
}
