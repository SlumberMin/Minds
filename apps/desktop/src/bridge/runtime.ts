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
