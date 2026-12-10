/**
 * Updater bridge — checks for and installs application updates.
 *
 * Uses Tauri's updater plugin which checks the GitHub Releases endpoint
 * configured in tauri.conf.json. The update flow is:
 * 1. checkForUpdate() - queries the endpoint for a newer version
 * 2. If available, downloadAndInstall() - downloads and installs the update
 *
 * The updater runs on app startup and can also be triggered manually from
 * the settings page.
 */
import { relaunch } from "@tauri-apps/plugin-process";
import { check as checkForUpdate } from "@tauri-apps/plugin-updater";
import { isTauriHost } from "./host";

export interface UpdateInfo {
	version: string;
	date?: string;
	body?: string;
}

export interface UpdateCheckResult {
	available: boolean;
	info: UpdateInfo | null;
	error: string | null;
}

/**
 * Check if an update is available.
 *
 * Returns the update info if available, or an error message if the check failed.
 * In non-Tauri environments (dev mode), returns { available: false, info: null, error: null }.
 */
export async function checkUpdate(): Promise<UpdateCheckResult> {
	if (!isTauriHost) {
		return { available: false, info: null, error: null };
	}

	try {
		const update = await checkForUpdate();
		if (update) {
			return {
				available: true,
				info: {
					version: update.version,
					date: update.date,
					body: update.body,
				},
				error: null,
			};
		}
		return { available: false, info: null, error: null };
	} catch (error) {
		return {
			available: false,
			info: null,
			error: error instanceof Error ? error.message : String(error),
		};
	}
}

/**
 * Download and install the update, then relaunch the app.
 *
 * The download progress is reported via the onProgress callback.
 * After installation, the app is automatically relaunched.
 */
export async function installUpdate(
	onProgress?: (progress: { downloaded: number; total: number }) => void,
): Promise<void> {
	if (!isTauriHost) {
		throw new Error("Updates are only available in the desktop app");
	}

	const update = await checkForUpdate();
	if (!update) {
		throw new Error("No update available");
	}

	let downloaded = 0;
	let total = 0;

	await update.downloadAndInstall((event) => {
		if (event.event === "Progress") {
			downloaded += event.data.chunkLength;
			onProgress?.({ downloaded, total });
		} else if (event.event === "Started") {
			total = event.data.contentLength ?? 0;
		}
	});

	// Relaunch after a short delay to let the UI show completion
	setTimeout(() => {
		void relaunch();
	}, 1000);
}
