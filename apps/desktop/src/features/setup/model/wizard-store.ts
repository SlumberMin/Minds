/**
 * Setup wizard store: drives the pure state machine and performs its effects.
 *
 * A9 is a skeleton: detection is real in the desktop shell (it reuses the
 * Phase 0 discovery command), while the managed download (release checklist R2)
 * is not implemented yet and reports that plainly instead of pretending to
 * work. The provider and approval-mode steps are UI-only until the OMP adapter
 * lands in line B, where `omp config` writes become possible.
 */
import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import {
	type ApprovalMode,
	beginObtaining,
	beginVerifying,
	chooseApprovalMode,
	type DetectedRuntime,
	detectionFailed,
	detectionSucceeded,
	effectFor,
	fail,
	finishChoosingMode,
	goBack as goBackState,
	initialWizardState,
	providerResolved,
	reportProgress,
	retry as retryState,
	verificationPassed,
	type WizardState,
} from "./wizard-state";

/** Marks the wizard as completed in Minds' own settings (not the runtime's). */
const COMPLETION_KEY = "minds.setup.completed";

/**
 * The approval mode the user chose.
 *
 * Stored here rather than pushed into the runtime's own config: ADR-0007 keeps
 * Minds out of `~/.omp` semantics, and the mode is passed per process on the
 * command line instead.
 */
const APPROVAL_MODE_KEY = "minds.setup.approvalMode";

export function savedApprovalMode(): ApprovalMode {
	try {
		const value = localStorage.getItem(APPROVAL_MODE_KEY);
		if (value === "read-only" || value === "ask-before-write" || value === "yolo") {
			return value;
		}
	} catch {
		// Storage may be unavailable; fall through to the safe default.
	}
	return "ask-before-write";
}

function saveApprovalMode(mode: ApprovalMode): void {
	try {
		localStorage.setItem(APPROVAL_MODE_KEY, mode);
	} catch {
		// ignore
	}
}

export function setupCompleted(): boolean {
	try {
		return localStorage.getItem(COMPLETION_KEY) === "1";
	} catch {
		return false;
	}
}

function markCompleted(): void {
	try {
		localStorage.setItem(COMPLETION_KEY, "1");
	} catch {
		// Storage may be unavailable (private mode); the wizard still finishes.
	}
}

/** Invalidate the marker, e.g. when the runtime is later uninstalled. */
export function resetSetup(): void {
	try {
		localStorage.removeItem(COMPLETION_KEY);
	} catch {
		// ignore
	}
}

export function detectPlatform(): "windows" | "unix" {
	if (typeof navigator === "undefined") return "unix";
	return /win/i.test(navigator.platform) ? "windows" : "unix";
}

interface WizardStore extends WizardState {
	/** Convenience: the platform the wizard should offer an install command for. */
	platform: "windows" | "unix";
	runDetection: () => Promise<void>;
	beginDownload: () => void;
	resolveProvider: (configured: boolean) => void;
	setApprovalMode: (mode: ApprovalMode) => void;
	finish: () => void;
	retry: () => void;
	goBack: () => void;
	copyInstallCommand: (command: string) => void;
}

async function performDetection(): Promise<DetectedRuntime | null> {
	const { detectRuntime, isTauriHost } = await import("../../../bridge");
	if (!isTauriHost) {
		// Browser preview: the synthetic runtime stands in for a real install so
		// the later steps are reachable during UI work. `?runtime=missing` walks
		// the uninstalled path (required to demo it before line B exists).
		if (typeof window !== "undefined") {
			const forced = new URLSearchParams(window.location.search).get("runtime");
			if (forced === "missing") return null;
		}
		return { version: "0.1.0 (synthetic)", source: "synthetic", path: null };
	}
	const info = await detectRuntime();
	if (!info.available) return null;
	return {
		version: info.version,
		source: info.source ?? "system",
		path: info.path,
	};
}

export const useWizardStore = create<WizardStore>()((set, get) => ({
	...initialWizardState,
	platform: detectPlatform(),

	runDetection: async () => {
		set({ step: "detecting", error: null, failedStep: null });
		try {
			const runtime = await performDetection();
			set((state) => (runtime ? detectionSucceeded(state, runtime) : detectionFailed(state)));
		} catch (error) {
			set((state) => fail(state, error instanceof Error ? error.message : String(error)));
		}
	},

	beginDownload: () => {
		set((state) => beginObtaining(state));
		if (effectFor(get())?.kind !== "download-runtime") return;

		void (async () => {
			try {
				// The pinned version, not "latest": the RPC client is matched to a
				// range and the service's latest has already moved past it.
				const version = await pinnedRuntimeVersion();
				await downloadRuntime(version);
				// Detection re-runs so the wizard shows the runtime it just got,
				// rather than trusting the download's word for it: the download
				// verified the bytes, not that they run.
				await get().runDetection();
			} catch (error) {
				const message = error instanceof Error ? error.message : String(error);
				set((current) => fail(current, message));
				// A failed download retries from detection: the file may be partly
				// there, and re-detecting is what tells the truth about it.
				set((current) => ({ ...current, failedStep: "missing" }));
			}
		})();
	},

	resolveProvider: (configured) => {
		set((state) => providerResolved(state, configured));
	},

	setApprovalMode: (mode) => {
		set((state) => chooseApprovalMode(state, mode));
	},

	finish: () => {
		const mode = get().approvalMode;
		set((state) => finishChoosingMode(state));
		markCompleted();
		saveApprovalMode(mode);
	},

	retry: () => {
		const next = retryState(get());
		set(next);
		// Retrying detection is the only automatic effect; everything else waits
		// for a user action on its own step.
		if (next.step === "detecting") void get().runDetection();
	},

	goBack: () => {
		set((state) => goBackState(state));
	},

	copyInstallCommand: (command) => {
		void navigator.clipboard?.writeText(command);
	},
}));

/** Re-exported so views can render progress without importing the machine. */
export { beginVerifying, reportProgress, verificationPassed };

/**
 * The runtime version Minds pins.
 *
 * Read from the shell rather than hard-coded here: `runtime.lock` is the single
 * source of truth, and a second copy in the renderer would drift silently.
 */
async function pinnedRuntimeVersion(): Promise<string> {
	const raw = await invoke<unknown>("pinned_runtime_version");
	if (typeof raw !== "string" || raw.length === 0) {
		throw new Error("无法确定要下载的 Runtime 版本");
	}
	return raw;
}

/** Download and verify the pinned runtime. */
async function downloadRuntime(version: string): Promise<void> {
	await invoke("download_runtime", { version });
}
