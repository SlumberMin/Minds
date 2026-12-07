/**
 * Appearance preferences that belong to Minds, not OMP.
 *
 * Kept in localStorage and applied as attributes on <html> so CSS owns the
 * rendering: no JS touches individual element styles, and a reload restores
 * the same look. OMP's own `theme.light`/`theme.dark` settings remain the
 * source of truth for the colour scheme — this only controls glass material.
 */

export type GlassMode = "liquid" | "classic";
export type GlassStrength = "subtle" | "balanced" | "vivid";

export interface AppearancePrefs {
	glass: GlassMode;
	strength: GlassStrength;
}

export const DEFAULT_APPEARANCE: AppearancePrefs = { glass: "liquid", strength: "balanced" };

const STORAGE_KEY = "minds.appearance";

/** Never trust a persisted value: a hand-edited or older key must not break startup. */
export function parseAppearance(raw: string | null): AppearancePrefs {
	if (!raw) return DEFAULT_APPEARANCE;
	try {
		const value: unknown = JSON.parse(raw);
		if (typeof value !== "object" || value === null) return DEFAULT_APPEARANCE;
		const record = value as Record<string, unknown>;
		return {
			glass: record.glass === "classic" ? "classic" : "liquid",
			strength:
				record.strength === "subtle" || record.strength === "vivid" ? record.strength : "balanced",
		};
	} catch {
		return DEFAULT_APPEARANCE;
	}
}

export function readAppearance(storage: Pick<Storage, "getItem"> = localStorage): AppearancePrefs {
	try {
		return parseAppearance(storage.getItem(STORAGE_KEY));
	} catch {
		return DEFAULT_APPEARANCE;
	}
}

export function writeAppearance(
	prefs: AppearancePrefs,
	storage: Pick<Storage, "setItem"> = localStorage,
): void {
	try {
		storage.setItem(STORAGE_KEY, JSON.stringify(prefs));
	} catch {
		// A blocked storage (private mode, quota) must not break the setting —
		// it simply will not survive a restart.
	}
}

/** Reflect the preference on <html>; CSS does the rest. */
export function applyAppearance(
	prefs: AppearancePrefs,
	root: HTMLElement = document.documentElement,
): void {
	root.dataset.glass = prefs.glass;
	root.dataset.glassStrength = prefs.strength;
}
