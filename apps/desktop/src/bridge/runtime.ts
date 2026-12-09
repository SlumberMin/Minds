import { invoke } from "@tauri-apps/api/core";

/** Mirror of the Rust `RuntimeInfoDto` (serde camelCase) in src-tauri/src/commands/runtime.rs. */
export interface RuntimeInfoDto {
	available: boolean;
	path: string | null;
	version: string | null;
	source: string | null;
	rawOutput: string | null;
}

/** Locate the OMP runtime. Used by the header status dot and, later, the setup wizard. */
export async function detectRuntime(): Promise<RuntimeInfoDto> {
	return invoke<RuntimeInfoDto>("detect_runtime");
}

/** The runtime version this build was tested against. */
export async function pinnedRuntimeVersion(): Promise<string> {
	const raw = await invoke<unknown>("pinned_runtime_version");
	if (typeof raw !== "string") throw new Error("pinned_runtime_version: expected a string");
	return raw;
}

/** Download and verify one runtime version into Minds' own data directory. */
export async function downloadRuntime(version: string): Promise<void> {
	await invoke("download_runtime", { version });
}

/** Mirror of `MaterialInfo` in src-tauri/src/material.rs. */
export interface MaterialInfo {
	/** `mica` / `acrylic` / `vibrancy` / `none (css glass only)`. */
	level: string;
	/** True only for a real OS material, never the CSS fallback. */
	native: boolean;
}

/**
 * The window material this session got.
 *
 * The renderer marks `<html>` with a class only when `native` is true: a
 * transparent body with nothing behind it shows the desktop, which is worse than
 * a flat surface.
 */
export async function windowMaterial(): Promise<MaterialInfo | null> {
	try {
		const raw = await invoke<unknown>("window_material");
		if (typeof raw !== "object" || raw === null) return null;
		const record = raw as Record<string, unknown>;
		return {
			level: typeof record.level === "string" ? record.level : "none",
			native: record.native === true,
		};
	} catch {
		// No shell, or an older one: the CSS fallback is the answer.
		return null;
	}
}
