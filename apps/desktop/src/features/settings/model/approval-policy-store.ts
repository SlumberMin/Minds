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
	resetApprovalPresets,
	setApprovalPolicy,
} from "../../../bridge";
import { addCustomRule, moveRule, removeRule, updateRule } from "./path-rules";

const EMPTY: ApprovalPolicy = {
	mode: "ask-before-write",
	rules: { presetVersion: 0, customized: false, rules: [] },
	hooks: [],
};

const UNREADABLE = "权限设置读不出来。请重新读取后再试。";
const UNSAVED = "权限设置没能保存。请重新读取后再试。";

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

/**
 * What an install kept in the renderer before the host owned the policy, or
 * null when there is nothing to carry over.
 *
 * A copy that cannot be read is left behind rather than half-migrated: writing
 * a table with one rule missing would drop a protection the user set up.
 */
function legacyPolicy(host: ApprovalPolicy): ApprovalPolicy | null {
	try {
		const rules = localStorage.getItem(LEGACY_RULES_KEY);
		const hooks = localStorage.getItem(LEGACY_HOOKS_KEY);
		const mode = localStorage.getItem(LEGACY_MODE_KEY);
		if (rules === null && hooks === null && mode === null) return null;
		return parseApprovalPolicy({
			mode: mode ?? host.mode,
			rules: rules === null ? host.rules : JSON.parse(rules),
			hooks: hooks === null ? host.hooks : JSON.parse(hooks),
		});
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
	saving: boolean;
	/** Why the last read or write failed, or null. */
	error: string | null;
	ensureLoaded: () => Promise<void>;
	reload: () => Promise<void>;
	setMode: (mode: PolicyMode) => Promise<void>;
	setDecision: (id: string, action: PathAction, decision: PathDecision) => void;
	move: (id: string, delta: -1 | 1) => void;
	remove: (id: string) => void;
	add: (path: string) => void;
	resetPresets: () => Promise<void>;
	addHook: (spec: HookSpec) => void;
	removeHook: (id: string) => void;
}

export const useApprovalPolicyStore = create<ApprovalPolicyState>()((set, get) => {
	let loading: Promise<void> | null = null;
	let writing: Promise<void> | null = null;

	const load = async () => {
		try {
			const policy = await approvalPolicy();
			if (!policy) {
				set({ hosted: false, loaded: true, error: null });
				return;
			}
			let saved = policy;
			if (!alreadyMigrated()) {
				const legacy = legacyPolicy(policy);
				if (legacy) {
					const migrated = await setApprovalPolicy(legacy, true);
					if (!migrated) throw new Error(UNSAVED);
					saved = migrated;
				}
				markMigrated();
			}
			set({ policy: saved, hosted: true, loaded: true, error: null });
		} catch {
			set({ loaded: true, hosted: false, error: UNREADABLE });
		}
	};

	// Each edit starts from the previous acknowledgement. Never advertise a
	// requested mode or send it along with a later rule edit after a failure.
	const mutate = (edit: "reset" | ((policy: ApprovalPolicy) => ApprovalPolicy)) => {
		const apply = async () => {
			if (!get().loaded) await get().ensureLoaded();
			const { policy, hosted, error } = get();
			if (error) return;
			const next = edit === "reset" ? null : edit(policy);
			if (!hosted) {
				if (next) set({ policy: next });
				return;
			}
			try {
				const saved = await (next ? setApprovalPolicy(next) : resetApprovalPresets());
				if (!saved) throw new Error(UNSAVED);
				set({ policy: saved, error: null });
			} catch {
				set({ error: UNSAVED });
			}
		};
		set({ saving: true });
		const work = (writing ? writing.then(apply) : apply()).finally(() => {
			if (writing === work) {
				writing = null;
				set({ saving: false });
			}
		});
		writing = work;
		return work;
	};

	return {
		policy: EMPTY,
		loaded: false,
		hosted: true,
		saving: false,
		error: null,

		ensureLoaded: () => {
			if (get().loaded) return Promise.resolve();
			loading ??= load().finally(() => {
				loading = null;
			});
			return loading;
		},

		reload: async () => {
			if (writing) await writing;
			set({ loaded: false, error: null });
			await get().ensureLoaded();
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

		resetPresets: () => mutate("reset"),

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
