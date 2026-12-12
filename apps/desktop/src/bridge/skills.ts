import { invoke } from "@tauri-apps/api/core";
import { asArrayField, asRecord, asStringField } from "./parse";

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
	const record = asRecord(value, "skills snapshot");
	const skills = asArrayField(record, "skills", "skills snapshot");
	const ignored = asArrayField(record, "ignored", "skills snapshot");
	const warnings = record.warnings;

	return {
		skills: skills.map((item, index) => {
			const entry = asRecord(item, `skills[${index}]`);
			const path = `skills[${index}]`;
			return {
				name: asStringField(entry, "name", path),
				description: asStringField(entry, "description", path),
				filePath: asStringField(entry, "filePath", path),
				baseDir: asStringField(entry, "baseDir", path),
				source: asStringField(entry, "source", path),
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
