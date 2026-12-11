import type { MotionLevel, PersonalityId } from "@minds/expression";
import { create } from "zustand";

const KEY = "minds.expression.preferences";

export interface ExpressionSettings {
	enabled: boolean;
	level: MotionLevel;
	personality: Exclude<PersonalityId, "custom">;
}

const DEFAULTS: ExpressionSettings = { enabled: true, level: "normal", personality: "rational" };

/** Validated at the boundary: a hand-edited or stale value falls back to defaults. */
function load(): ExpressionSettings {
	try {
		const raw: unknown = JSON.parse(localStorage.getItem(KEY) ?? "null");
		if (!raw || typeof raw !== "object") return DEFAULTS;
		const value = raw as Record<string, unknown>;
		return {
			enabled: typeof value.enabled === "boolean" ? value.enabled : DEFAULTS.enabled,
			level: ["subtle", "normal", "expressive"].includes(value.level as string)
				? (value.level as MotionLevel)
				: DEFAULTS.level,
			personality: ["rational", "creative", "minimal"].includes(value.personality as string)
				? (value.personality as ExpressionSettings["personality"])
				: DEFAULTS.personality,
		};
	} catch {
		return DEFAULTS;
	}
}

interface PreferencesStore extends ExpressionSettings {
	update: (patch: Partial<ExpressionSettings>) => void;
}

export const useExpressionPreferences = create<PreferencesStore>()((set, get) => ({
	...load(),
	update: (patch) => {
		set(patch);
		const { enabled, level, personality } = get();
		try {
			localStorage.setItem(KEY, JSON.stringify({ enabled, level, personality }));
		} catch {
			// Storage full or blocked: the choice still holds for this run.
		}
	},
}));
