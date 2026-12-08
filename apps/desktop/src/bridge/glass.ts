import { invoke } from "@tauri-apps/api/core";
import { isTauriHost } from "./host";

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

/**
 * Whether the overlay can open on this run.
 *
 * Asked once at startup so the palette can state the reason instead of
 * offering a command that would quietly do nothing.
 */
export async function glassOverlayAvailable(): Promise<boolean> {
	if (!isTauriHost) return false;
	const available = await invoke<unknown>("glass_overlay_available");
	return available === true;
}

/**
 * Hide the overlay and bring the shell window forward.
 *
 * The overlay's own renderer cannot do this: `core:window:default` grants
 * getters only, and widening the ACL for one call would give a floating panel
 * the right to move every window in the app. The shell asks Rust instead.
 */
export async function dismissGlassOverlay(): Promise<void> {
	if (!isTauriHost) return;
	await invoke("dismiss_glass_overlay");
}
