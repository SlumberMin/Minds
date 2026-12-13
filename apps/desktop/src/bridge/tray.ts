import { invoke } from "@tauri-apps/api/core";
import { isTauriHost } from "./host";

async function trayCommand(command: "tray_available" | "hide_to_tray"): Promise<boolean> {
	if (!isTauriHost) return false;
	const value = await invoke<unknown>(command);
	if (typeof value !== "boolean") throw new TypeError(`${command}: expected a boolean`);
	return value;
}

export function trayAvailable(): Promise<boolean> {
	return trayCommand("tray_available");
}

/** False means the tray is unavailable and the host kept the window visible. */
export function hideToTray(): Promise<boolean> {
	return trayCommand("hide_to_tray");
}
