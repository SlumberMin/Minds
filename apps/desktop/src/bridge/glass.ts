import { invoke } from "@tauri-apps/api/core";

/**
 * Ask the shell to open the glass overlay.
 *
 * The native tier is opt-in on the Rust side, so the call is safe to make
 * unconditionally: it answers false when the overlay is not wanted, and the
 * CSS glass carries the interaction layer instead.
 */
export async function openGlassOverlay(): Promise<boolean> {
	const opened = await invoke<unknown>("open_glass_overlay");
	return opened === true;
}
