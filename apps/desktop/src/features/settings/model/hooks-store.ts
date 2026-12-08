/**
 * User-configured lifecycle hooks (migration 4.9).
 *
 * Same storage policy as the path rules: Minds' own settings live in the
 * renderer's localStorage (ADR-0007 keeps us out of `~/.omp`). The list is
 * validated field by field and discarded as a whole when unreadable — one
 * broken script entry must not silently remove the others.
 */
import { create } from "zustand";
import { HOOK_EVENTS, type HookEvent, type HookSpec } from "../../../bridge";

const STORAGE_KEY = "minds.settings.hooks";
const UNREADABLE = "已保存的钩子配置无法读取，已清空。";
const UNSAVED = "钩子配置没能保存，刷新后会丢失这次修改。";

function parseSpec(value: unknown): HookSpec | null {
	if (typeof value !== "object" || value === null) return null;
	const record = value as Record<string, unknown>;
	if (typeof record.id !== "string" || typeof record.command !== "string") return null;
	if (
		typeof record.event !== "string" ||
		!(HOOK_EVENTS as readonly string[]).includes(record.event)
	) {
		return null;
	}
	if (typeof record.timeoutS !== "number" || !Number.isFinite(record.timeoutS)) return null;
	const matcher = record.matcher;
	const statusMessage = record.statusMessage;
	return {
		id: record.id,
		event: record.event as HookEvent,
		command: record.command,
		timeoutS: record.timeoutS,
		...(typeof matcher === "string" ? { matcher } : {}),
		...(typeof statusMessage === "string" ? { statusMessage } : {}),
	};
}

function readStored(): { hooks: HookSpec[]; error: string | null } {
	try {
		const raw = localStorage.getItem(STORAGE_KEY);
		if (!raw) return { hooks: [], error: null };
		const parsed: unknown = JSON.parse(raw);
		if (!Array.isArray(parsed)) return { hooks: [], error: UNREADABLE };
		const hooks: HookSpec[] = [];
		for (const entry of parsed) {
			const spec = parseSpec(entry);
			if (!spec) return { hooks: [], error: UNREADABLE };
			hooks.push(spec);
		}
		return { hooks, error: null };
	} catch {
		return { hooks: [], error: UNREADABLE };
	}
}

interface HooksState {
	hooks: HookSpec[];
	error: string | null;
	loaded: boolean;
	ensureLoaded: () => void;
	addHook: (spec: HookSpec) => void;
	removeHook: (id: string) => void;
}

function persist(hooks: HookSpec[]): string | null {
	try {
		localStorage.setItem(STORAGE_KEY, JSON.stringify(hooks));
		return null;
	} catch {
		return UNSAVED;
	}
}

export const useHooksStore = create<HooksState>((set, get) => ({
	hooks: [],
	error: null,
	loaded: false,
	ensureLoaded: () => {
		if (get().loaded) return;
		const { hooks, error } = readStored();
		set({ hooks, error, loaded: true });
	},
	addHook: (spec) => {
		const hooks = [...get().hooks.filter((entry) => entry.id !== spec.id), spec];
		set({ hooks, error: persist(hooks) });
	},
	removeHook: (id) => {
		const hooks = get().hooks.filter((entry) => entry.id !== id);
		set({ hooks, error: persist(hooks) });
	},
}));
