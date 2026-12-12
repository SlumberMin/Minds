import type { ThinkingLevel } from "@minds/runtime-contract";
import { invoke } from "@tauri-apps/api/core";

/** Mirror of `SettingEntry` in crates/runtime-omp/src/settings.rs. */
export interface SettingEntry {
	key: string;
	/** `string`, `boolean`, `number`, `enum`, `array`, `record`. */
	kind: string;
	value: unknown;
	description: string;
	choices: string[] | null;
	/** `user` when `config.yml` sets the key; absent for a runtime default. */
	source: string | null;
}

/** Mirror of `ModelEntry`. */
export interface ModelEntry {
	provider: string;
	kind: string;
	id: string;
	selector: string;
	name: string;
	contextWindow: number | null;
	maxTokens: number | null;
	reasoning: boolean;
	thinking: string[];
	input: string[];
	pricingStatus: string | null;
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

function asObject(value: unknown, path: string): Record<string, unknown> {
	if (typeof value !== "object" || value === null) {
		throw new Error(`${path}: expected an object`);
	}
	return value as Record<string, unknown>;
}

function asString(record: Record<string, unknown>, key: string, path: string): string {
	const field = record[key];
	if (typeof field !== "string") throw new Error(`${path}.${key}: expected a string`);
	return field;
}

function optionalNumber(record: Record<string, unknown>, key: string): number | null {
	const field = record[key];
	return typeof field === "number" && Number.isFinite(field) ? field : null;
}

function stringList(record: Record<string, unknown>, key: string): string[] {
	const field = record[key];
	if (!Array.isArray(field)) return [];
	return field.filter((item): item is string => typeof item === "string");
}

function parseSetting(value: unknown, path: string): SettingEntry {
	const record = asObject(value, path);
	const choices = record.choices;
	return {
		key: asString(record, "key", path),
		kind: asString(record, "kind", path),
		// A setting with no value in any layer arrives as null.
		value: record.value ?? null,
		description: typeof record.description === "string" ? record.description : "",
		choices: Array.isArray(choices)
			? choices.filter((choice): choice is string => typeof choice === "string")
			: null,
		source: typeof record.source === "string" ? record.source : null,
	};
}

function parseModel(value: unknown, path: string): ModelEntry {
	const record = asObject(value, path);
	return {
		provider: asString(record, "provider", path),
		kind: asString(record, "kind", path),
		id: asString(record, "id", path),
		selector: asString(record, "selector", path),
		name: asString(record, "name", path),
		contextWindow: optionalNumber(record, "contextWindow"),
		maxTokens: optionalNumber(record, "maxTokens"),
		reasoning: record.reasoning === true,
		thinking: stringList(record, "thinking"),
		input: stringList(record, "input"),
		pricingStatus: typeof record.pricingStatus === "string" ? record.pricingStatus : null,
	};
}

/**
 * Settings with the user's values already merged in.
 *
 * The shell reads `config.yml` for values (0.09 ms) and uses a cached schema for
 * types and descriptions, so this does not pay the ~750 ms an `omp config list`
 * call costs.
 */
export async function settingsSnapshot(): Promise<SettingEntry[]> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("settings_snapshot");
	} catch (error) {
		throw toError(error);
	}
	const record = asObject(raw, "settings snapshot");
	const entries = record.entries;
	if (!Array.isArray(entries)) throw new Error("settings snapshot.entries: expected an array");
	return entries.map((entry, index) => parseSetting(entry, `entries[${index}]`));
}

/** The model catalog, read from `models.yml`. */
export async function modelsSnapshot(): Promise<ModelEntry[]> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("models_snapshot");
	} catch (error) {
		throw toError(error);
	}
	const record = asObject(raw, "model snapshot");
	const models = record.models;
	if (!Array.isArray(models)) throw new Error("model snapshot.models: expected an array");
	return models.map((entry, index) => parseModel(entry, `models[${index}]`));
}

/** Change one setting. The shell validates the value against its type first. */
export async function setSetting(key: string, value: string): Promise<void> {
	try {
		await invoke("set_setting", { key, value });
	} catch (error) {
		throw toError(error);
	}
}

/** Warm the shell's copy of the schema so a later write need not re-read it. */
export async function cacheSettings(): Promise<void> {
	try {
		await invoke("cache_settings");
	} catch (error) {
		throw toError(error);
	}
}

/** Models the runtime can run. */
export async function listModels(): Promise<ModelEntry[]> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("list_models");
	} catch (error) {
		throw toError(error);
	}
	if (!Array.isArray(raw)) throw new Error("models: expected an array");
	return raw.map((entry, index) => parseModel(entry, `models[${index}]`));
}

/** Where the local log lives, or null when logging is off. */
export async function diagnosticsPath(): Promise<string | null> {
	try {
		const raw = await invoke<unknown>("diagnostics_path");
		return typeof raw === "string" ? raw : null;
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Write a renderer-side problem into the same log.
 *
 * The renderer cannot touch files, and a crash here is exactly what a bug
 * report needs; one log for both sides keeps the timeline in one place.
 */
export async function logFromRenderer(
	level: "info" | "warn" | "error",
	scope: string,
	message: string,
): Promise<void> {
	try {
		await invoke("log_from_renderer", { level, scope, message });
	} catch {
		// Logging must never be the thing that breaks a caller.
	}
}

/**
 * Every setting, straight from the CLI.
 *
 * The slow path (~750 ms, it boots Node). Used only when no cached schema
 * exists yet, or by a caller that needs the runtime's current view rather than
 * the merged snapshot.
 */
export async function listSettings(): Promise<SettingEntry[]> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("settings_snapshot");
	} catch (error) {
		throw toError(error);
	}
	const record = asObject(raw, "settings snapshot");
	const entries = record.entries;
	if (!Array.isArray(entries)) throw new Error("settings snapshot.entries: expected an array");
	return entries.map((entry, index) => parseSetting(entry, `entries[${index}]`));
}

/**
 * Switch the open session to another model.
 *
 * Scoped to the session, which is what a picker above a transcript means. A
 * global default would be a different action (it writes `models.yml`) and is not
 * offered here.
 */
export async function switchModel(
	sessionId: string,
	provider: string,
	modelId: string,
): Promise<void> {
	try {
		await invoke("switch_model", { sessionId, provider, modelId });
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Change how hard the model thinks for the open session.
 *
 * The runtime clamps a level the active model does not accept, so what comes
 * back on `model-changed` is the authority rather than what was sent here.
 */
export async function setThinkingLevel(sessionId: string, level: ThinkingLevel): Promise<void> {
	try {
		await invoke("set_thinking_level", { sessionId, level });
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Begin an OAuth login for a provider on the open session.
 *
 * This only kicks the flow off: the continuation arrives as `open-url` /
 * `input` requests rendered in the conversation view, where the user completes
 * the browser step. Authentication state is read back via `login_providers`.
 */
export async function beginLogin(sessionId: string, providerId: string): Promise<void> {
	try {
		await invoke("begin_login", { sessionId, providerId });
	} catch (error) {
		throw toError(error);
	}
}

/** The diagnostics report, as text the user can read before sharing. */
export async function diagnosticsReport(): Promise<string> {
	try {
		const raw = await invoke<unknown>("diagnostics_report");
		return typeof raw === "string" ? raw : "";
	} catch (error) {
		throw toError(error);
	}
}

/**
 * Write the diagnostics report into the given directory as
 * `minds-diagnostics.txt`; resolves to the full path for display.
 *
 * The directory comes from the shell's own folder dialog — the shell decides
 * where, this function only writes.
 */
export async function saveDiagnostics(directory: string): Promise<string> {
	let raw: unknown;
	try {
		raw = await invoke<unknown>("save_diagnostics", { directory });
	} catch (error) {
		throw toError(error);
	}
	if (typeof raw !== "string") throw new Error("save diagnostics: expected a path");
	return raw;
}

export interface NewProvider {
	name: string;
	baseUrl: string;
	api: string;
	apiKey: string;
	models: string[];
}

/** Insert a custom provider into OMP's models.yml (host merges, never overwrites). */
export async function addCustomProvider(provider: NewProvider): Promise<void> {
	try {
		await invoke("add_custom_provider", { provider });
	} catch (error) {
		throw toError(error);
	}
}
