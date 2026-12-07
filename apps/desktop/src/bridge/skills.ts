import { invoke } from "@tauri-apps/api/core";

/** Mirror of `SkillSummary` in crates/runtime-omp/src/skills.rs. */
export interface SkillSummary {
	name: string;
	description: string;
	filePath: string;
	baseDir: string;
	source: string;
	hide: boolean;
}

/** Mirror of `SkillsSnapshot`. */
export interface SkillsSnapshot {
	skills: SkillSummary[];
	ignored: string[];
	warnings: string[];
}

/** Parse only the fields we render. Unknown runtime fields are ignored. */
export function parseSkillsSnapshot(value: unknown): SkillsSnapshot {
	if (typeof value !== "object" || value === null) {
		throw new Error("skills snapshot: expected an object");
	}
	const record = value as Record<string, unknown>;
	const skills = record.skills;
	const ignored = record.ignored;
	const warnings = record.warnings;
	if (!Array.isArray(skills)) throw new Error("skills snapshot.skills: expected an array");
	if (!Array.isArray(ignored)) throw new Error("skills snapshot.ignored: expected an array");

	const text = (field: Record<string, unknown>, key: string, path: string): string => {
		const fieldValue = field[key];
		if (typeof fieldValue !== "string") throw new Error(`${path}.${key}: expected a string`);
		return fieldValue;
	};

	return {
		skills: skills.map((item, index) => {
			if (typeof item !== "object" || item === null) {
				throw new Error(`skills[${index}]: expected an object`);
			}
			const entry = item as Record<string, unknown>;
			return {
				name: text(entry, "name", `skills[${index}]`),
				description: text(entry, "description", `skills[${index}]`),
				filePath: text(entry, "filePath", `skills[${index}]`),
				baseDir: text(entry, "baseDir", `skills[${index}]`),
				source: text(entry, "source", `skills[${index}]`),
				hide: entry.hide === true,
			};
		}),
		ignored: ignored.map((item, index) => {
			if (typeof item !== "string") throw new Error(`ignored[${index}]: expected a string`);
			return item;
		}),
		warnings: Array.isArray(warnings)
			? warnings.map((item, index) => {
					if (typeof item !== "string") throw new Error(`warnings[${index}]: expected a string`);
					return item;
				})
			: [],
	};
}

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

/** Discover skills through OMP, in the given workspace (or user scope). */
export async function skillsSnapshot(workspaceId: string | null): Promise<SkillsSnapshot> {
	try {
		return parseSkillsSnapshot(await invoke<unknown>("skills_snapshot", { workspaceId }));
	} catch (error) {
		throw toError(error);
	}
}

/** Replace the complete ignore list; OMP's config command writes it. */
export async function skillsSetIgnored(names: string[]): Promise<void> {
	try {
		await invoke("skills_set_ignored", { names });
	} catch (error) {
		throw toError(error);
	}
}
