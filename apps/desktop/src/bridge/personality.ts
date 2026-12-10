import { invoke } from "@tauri-apps/api/core";

export interface PersonalityPrefs {
	noEmojis: boolean;
	explainWhy: boolean;
	proactive: boolean;
	commentLang: string;
}

export interface PersonalitySnapshot {
	style: string;
	styles: string[];
	identity: string;
	prefs: PersonalityPrefs;
	reviewLevel: string;
	reviewLevelKey: string;
	antiSycophancy: string;
	language: string;
}

export interface PersonalitySaveInput {
	style: string;
	noEmojis: boolean;
	explainWhy: boolean;
	proactive: boolean;
	commentLang: string;
	reviewLevel: string;
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

function parsePrefs(value: unknown): PersonalityPrefs {
	if (typeof value !== "object" || value === null) {
		return { noEmojis: true, explainWhy: true, proactive: true, commentLang: "english" };
	}
	const record = value as Record<string, unknown>;
	return {
		noEmojis: record.noEmojis === true,
		explainWhy: record.explainWhy !== false,
		proactive: record.proactive !== false,
		commentLang: typeof record.commentLang === "string" ? record.commentLang : "english",
	};
}

function parseSnapshot(value: unknown): PersonalitySnapshot {
	if (typeof value !== "object" || value === null) {
		throw new Error("personality snapshot: expected an object");
	}
	const record = value as Record<string, unknown>;
	const text = (key: string): string =>
		typeof record[key] === "string" ? (record[key] as string) : "";
	const strings = (key: string): string[] => {
		const field = record[key];
		if (!Array.isArray(field)) return [];
		return field.filter((item): item is string => typeof item === "string");
	};
	return {
		style: text("style"),
		styles: strings("styles"),
		identity: text("identity"),
		prefs: parsePrefs(record.prefs),
		reviewLevel: text("reviewLevel"),
		reviewLevelKey: text("reviewLevelKey"),
		antiSycophancy: text("antiSycophancy"),
		language: text("language"),
	};
}

export async function personalitySnapshot(): Promise<PersonalitySnapshot> {
	try {
		return parseSnapshot(await invoke<unknown>("personality_snapshot"));
	} catch (error) {
		throw toError(error);
	}
}

export async function personalitySave(input: PersonalitySaveInput): Promise<void> {
	try {
		await invoke("personality_save", { args: input });
	} catch (error) {
		throw toError(error);
	}
}
