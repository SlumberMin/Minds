/**
 * The approval policy as the renderer edits it.
 *
 * One document, owned by the host: path rules, hooks and the mode (ADR-0012).
 * The renderer reads it once, edits its copy and writes the whole thing back —
 * the host answers with what it now holds, so what the card later shows is what
 * the host will judge by.
 *
 * A browser preview has no host: the store stays usable in memory so the
 * settings page can be worked on, and says so instead of pretending to save.
 */
import { create } from "zustand";
import {
	type ApprovalPolicy,
	approvalPolicy,
	type HookSpec,
	type PathAction,
	type PathDecision,
	type PolicyMode,
	parseApprovalPolicy,
	parseHookSpec,
	resetApprovalPresets,
	setApprovalPolicy,
} from "../../../bridge";
import { addCustomRule, moveRule, removeRule, updateRule } from "./path-rules";

const EMPTY: ApprovalPolicy = {
	mode: "ask-before-write",
	rules: { presetVersion: 0, customized: false, rules: [] },
	hooks: [],
};

const UNREADABLE = "宿主里的审批策略读不出来，这次运行按空表处理。";
const UNSAVED = "审批策略没能保存，刷新后会回到宿主里已有的那份。";

/** Marks the one-time move of the pre-ADR-0012 renderer copies into the host. */
const MIGRATED_KEY = "minds.settings.approvalMigrated";
const LEGACY_RULES_KEY = "minds.settings.pathRules";
const LEGACY_HOOKS_KEY = "minds.settings.hooks";
const LEGACY_MODE_KEY = "minds.setup.approvalMode";

let ruleCounter = 0;
function newRuleId(): string {
	ruleCounter += 1;
	return `${Date.now().toString(36)}-${ruleCounter}`;
}

function readLegacy(key: string): unknown {
	try {
		const raw = localStorage.getItem(key);
		return raw === null ? null : JSON.parse(raw);
	} catch {
		return null;
	}
}

function legacyMode(): PolicyMode | null {
	try {
		const value = localStorage.getItem(LEGACY_MODE_KEY);
		return value === "read-only" || value === "ask-before-write" || value === "yolo" ? value : null;
	} catch {
		return null;
	}
}

/**
 * What an install kept in the renderer before the host owned the policy, or
 * null when there is nothing to carry over.
 *
 * A copy that cannot be read is left behind rather than half-migrated: writing
 * a table with one rule missing would drop a protection the user set up.
 */
function legacyPolicy(): ApprovalPolicy | null {
	const rules = readLegacy(LEGACY_RULES_KEY);
	const hooks = readLegacy(LEGACY_HOOKS_KEY);
	const mode = legacyMode();
	if (rules === null && hooks === null && mode === null) return null;
	try {
		const candidate = parseApprovalPolicy({
			mode: mode ?? EMPTY.mode,
			rules: rules ?? EMPTY.rules,
			hooks: Array.isArray(hooks)
				? hooks.map((hook) => parseHookSpec(hook)).filter((hook) => hook !== null)
				: [],
		});
		if (candidate.rules.rules.length === 0 && candidate.hooks.length === 0 && mode === null) {
			return null;
		}
		return candidate;
	} catch {
		return null;
	}
}

function markMigrated(): void {
	try {
		localStorage.setItem(MIGRATED_KEY, "1");
	} catch {
		// Storage unavailable: the next start simply tries again.
	}
}

function alreadyMigrated(): boolean {
	try {
		return localStorage.getItem(MIGRATED_KEY) === "1";
	} catch {
		return false;
	}
}

export interface ApprovalPolicyState {
	policy: ApprovalPolicy;
	/** False until the host answered, or until a preview found there is none. */
	loaded: boolean;
	/** False when there is no host to read from or write to. */
	hosted: boolean;
	/** Why the last read or write failed, or null. */
	error: string | null;
	ensureLoaded: () => Promise<void>;
	setMode: (mode: PolicyMode) => void;
	setDecision: (id: string, action: PathAction, decision: PathDecision) => void;
	move: (id: string, delta: -1 | 1) => void;
	remove: (id: string) => void;
	add: (path: string) => void;
	resetPresets: () => Promise<void>;
	addHook: (spec: HookSpec) => void;
	removeHook: (id: string) => void;
}

export const useApprovalPolicyStore = create<ApprovalPolicyState>()((set, get) => {
	/**
	 * Edit the policy and write it back.
	 *
	 * An edit waits for the host's copy when it has not arrived yet: writing
	 * before that would send an empty table over the user's own rules.
	 */
	const mutate = (edit: (policy: ApprovalPolicy) => ApprovalPolicy): void => {
		const apply = (): void => {
			const next = edit(get().policy);
			set({ policy: next });
			if (!get().hosted) return;
			void setApprovalPolicy(next)
				.then((saved) => set({ policy: saved ?? next, error: null }))
				.catch(() => set({ error: UNSAVED }));
		};
		if (get().loaded) apply();
		else void get().ensureLoaded().then(apply);
	};

	return {
		policy: EMPTY,
		loaded: false,
		hosted: true,
		error: null,

		ensureLoaded: async () => {
			if (get().loaded) return;
			try {
				const policy = await approvalPolicy();
				if (!policy) {
					set({ hosted: false, loaded: true, error: null });
					return;
				}
				if (!alreadyMigrated()) {
					const legacy = legacyPolicy();
					markMigrated();
					if (legacy) {
						const saved = await setApprovalPolicy(legacy);
						set({ policy: saved ?? legacy, loaded: true, error: null });
						return;
					}
				}
				set({ policy, loaded: true, error: null });
			} catch {
				// Nothing was read, so nothing may be written back over it.
				set({ loaded: true, hosted: false, error: UNREADABLE });
			}
		},

		setMode: (mode) => mutate((policy) => ({ ...policy, mode })),

		setDecision: (id, action, decision) => {
			const patch =
				action === "read"
					? { read: decision }
					: action === "write"
						? { write: decision }
						: { delete: decision };
			mutate((policy) => ({ ...policy, rules: updateRule(policy.rules, id, patch) }));
		},

		move: (id, delta) =>
			mutate((policy) => ({ ...policy, rules: moveRule(policy.rules, id, delta) })),

		remove: (id) => mutate((policy) => ({ ...policy, rules: removeRule(policy.rules, id) })),

		/** A new rule starts out asking about everything; the user then narrows it. */
		add: (path) => {
			const trimmed = path.trim();
			if (trimmed.length === 0) return;
			mutate((policy) => ({
				...policy,
				rules: addCustomRule(
					policy.rules,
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
			}));
		},

		resetPresets: async () => {
			if (!get().hosted) return;
			try {
				const policy = await resetApprovalPresets();
				if (policy) set({ policy, error: null });
			} catch {
				set({ error: UNSAVED });
			}
		},

		addHook: (spec) =>
			mutate((policy) => ({
				...policy,
				hooks: [...policy.hooks.filter((hook) => hook.id !== spec.id), spec],
			})),

		removeHook: (id) =>
			mutate((policy) => ({
				...policy,
				hooks: policy.hooks.filter((hook) => hook.id !== id),
			})),
	};
});

/** The mode the host currently holds, for callers that only need that. */
export function currentMode(): PolicyMode {
	return useApprovalPolicyStore.getState().policy.mode;
}
