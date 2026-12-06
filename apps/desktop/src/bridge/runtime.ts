import { invoke } from "@tauri-apps/api/core";

/** Mirror of the Rust `RuntimeInfoDto` (serde camelCase) in src-tauri/src/lib.rs. */
export interface RuntimeInfoDto {
	available: boolean;
	path: string | null;
	version: string | null;
	source: string | null;
	rawOutput: string | null;
}

export async function detectRuntime(): Promise<RuntimeInfoDto> {
	return invoke<RuntimeInfoDto>("detect_runtime");
}
