/**
 * The path rule table as the app holds it: what was saved, what changed it,
 * and where the next change is written.
 *
 * Minds' own settings live in the renderer's storage — the same place the
 * approval mode and the appearance live. ADR-0007 keeps Minds out of `~/.omp`,
 * and there is no app-owned file store to extend, so a rule table in a file
 * would be a second persistence mechanism for one feature.
 */
import { create } from "zustand";
import {
	addCustomRule,
	defaultRuleSet,
	type MatchOptions,
	moveRule,
	type PathAction,
	type PathDecision,
	type PathRule,
	type PathRuleSet,
	PRESET_RULES,
	PRESET_VERSION,
	removeRule,
	resetPresets,
	updateRule,
	upgradePresets,
} from "./path-rules";

const STORAGE_KEY = "minds.settings.pathRules";

const UNREADABLE = "已保存的路径规则无法读取，已恢复预置规则。";
const UNSAVED = "路径规则没能保存，刷新后会丢失这次修改。";

function asDecision(value: unknown): PathDecision | null {
	return value === "allow" || value === "ask" || value === "deny" ? value : null;
}

/** One stored rule, or null when any field is missing or mistyped. */
function parseRule(value: unknown): PathRule | null {
	if (typeof value !== "object" || value === null) return null;
	const record = value as Record<string, unknown>;
	const read = asDecision(record.read);
	const write = asDecision(record.write);
	const del = asDecision(record.delete);
	if (typeof record.id !== "string" || typeof record.path !== "string") return null;
	if (record.source !== "preset" && record.source !== "custom") return null;
	if (typeof record.isDirectory !== "boolean") return null;
	if (!read || !write || !del) return null;
	return {
		id: record.id,
		source: record.source,
		path: record.path,
		isDirectory: record.isDirectory,
		read,
		write,
		delete: del,
	};
}

/**
 * The whole stored table, or null when it cannot be trusted.
 *
 * All or nothing: a table with one unreadable entry is discarded rather than
 * partially kept, because a dropped rule is a rule that no longer protects
 * anything and the user would not be told.
 */
function parseSet(value: unknown): PathRuleSet | null {
	if (typeof value !== "object" || value === null) return null;
	const record = value as Record<string, unknown>;
	if (!Array.isArray(record.rules)) return null;
	const rules: PathRule[] = [];
	for (const entry of record.rules) {
		const rule = parseRule(entry);
		if (!rule) return null;
		rules.push(rule);
	}
	return {
		presetVersion: typeof record.presetVersion === "number" ? record.presetVersion : 0,
		customized: record.customized === true,
		rules,
	};
}

function readStored(): { set: PathRuleSet; error: string | null } {
	try {
		const raw = localStorage.getItem(STORAGE_KEY);
		if (!raw) return { set: defaultRuleSet(), error: null };
		const parsed = parseSet(JSON.parse(raw));
		if (!parsed) return { set: defaultRuleSet(), error: UNREADABLE };
		// A newer app ships newer presets; an unedited table takes them.
		return { set: upgradePresets(parsed, PRESET_RULES, PRESET_VERSION), error: null };
	} catch {
		return { set: defaultRuleSet(), error: UNREADABLE };
	}
}

function writeStored(set: PathRuleSet): string | null {
	try {
		localStorage.setItem(STORAGE_KEY, JSON.stringify(set));
		return null;
	} catch {
		return UNSAVED;
	}
}

/** Windows paths compare case-insensitively; a drive letter or UNC root says so. */
function windowsPaths(home: string): boolean {
	return /^[A-Za-z]:/.test(home) || home.startsWith("\\\\");
}

let ruleCounter = 0;
function newRuleId(): string {
	ruleCounter += 1;
	return `${Date.now().toString(36)}-${ruleCounter}`;
}

export interface PathRulesState {
	set: PathRuleSet;
	/** Null until the home directory is known: `~` rules cannot resolve before that. */
	matchOptions: MatchOptions | null;
	/** Why the last read or write failed, or null. */
	error: string | null;
	ensureLoaded: () => Promise<void>;
	setDecision: (id: string, action: PathAction, decision: PathDecision) => void;
	move: (id: string, delta: -1 | 1) => void;
	remove: (id: string) => void;
	add: (path: string) => void;
	reset: () => void;
}

const initial = readStored();

export const usePathRulesStore = create<PathRulesState>()((set, get) => {
	const commit = (next: PathRuleSet): void => {
		set({ set: next, error: writeStored(next) });
	};

	return {
		set: initial.set,
		matchOptions: null,
		error: initial.error,

		ensureLoaded: async () => {
			if (get().matchOptions) return;
			const { homeDirectory } = await import("../../../bridge");
			const home = await homeDirectory();
			if (!home) return;
			set({ matchOptions: { home, caseInsensitive: windowsPaths(home) } });
		},

		setDecision: (id, action, decision) => {
			const patch =
				action === "read"
					? { read: decision }
					: action === "write"
						? { write: decision }
						: { delete: decision };
			commit(updateRule(get().set, id, patch));
		},

		move: (id, delta) => commit(moveRule(get().set, id, delta)),

		remove: (id) => commit(removeRule(get().set, id)),

		/** A new rule starts out asking about everything; the user then narrows it. */
		add: (path) => {
			const trimmed = path.trim();
			if (trimmed.length === 0) return;
			commit(
				addCustomRule(
					get().set,
					{
						path: trimmed,
						// A trailing separator is how a directory is written in this table.
						isDirectory: /[\\/]$/.test(trimmed),
						read: "ask",
						write: "ask",
						delete: "ask",
					},
					newRuleId(),
				),
			);
		},

		reset: () => commit(resetPresets(get().set)),
	};
});
