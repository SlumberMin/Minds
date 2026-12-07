/** Pure helpers for the header model picker. */
import type { ModelEntry } from "../bridge";

export interface CurrentModel {
	provider: string;
	modelId: string;
	modelName: string;
}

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
