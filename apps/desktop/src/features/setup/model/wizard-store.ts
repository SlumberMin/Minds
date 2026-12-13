/**
 * Setup wizard store: drives the pure state machine and performs its effects.
 *
 * Detection is not this store's own question: the engine store asks the host
 * once and the wizard reads the verdict, so the wizard, the header dot and the
 * session cannot hold different opinions about whether an engine is usable.
 */
import { create } from "zustand";
import {
	downloadRuntime,
	type EngineStatus,
	isTauriHost,
	pinnedRuntimeVersion,
} from "../../../bridge";
import { useEngineStore } from "../../engine/model/engine-store";
import { useApprovalPolicyStore } from "../../settings/model/approval-policy-store";
import {
	type ApprovalMode,
	acceptInstalled,
	advanceOptionalStep,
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
	retry as retryState,
	verificationPassed,
	versionMismatch,
	type WizardState,
} from "./wizard-state";

/** Marks the wizard as completed in Minds' own settings (not the runtime's). */
const COMPLETION_KEY = "minds.setup.completed";

/**
 * The approval mode the user chose.
 *
 * The host holds it (ADR-0012): it launches the runtime under this mode and
 * judges answers with it, so a copy in the renderer could only drift.
 */
export function savedApprovalMode(): ApprovalMode {
	return useApprovalPolicyStore.getState().policy.mode;
}

/** A browser preview intentionally holds the policy in memory. A desktop must have a host. */
function confirmedMode(): ApprovalMode | null {
	const { loaded, hosted, saving, error, policy } = useApprovalPolicyStore.getState();
	return loaded && (hosted || !isTauriHost) && !saving && !error ? policy.mode : null;
}

const READ_ERROR = "无法确认当前操作权限。请重新读取，确认后再继续。";
const SAVE_ERROR = "未能确认权限已保存。请重新读取并核对你的选择。";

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

/**
 * Invalidate the marker, e.g. when the engine is later uninstalled.
 *
 * The wizard's own state goes back to the start as well: re-entering it on a
 * finished step would show "设置完成" to someone whose engine just vanished.
 */
export function resetSetup(): void {
	try {
		localStorage.removeItem(COMPLETION_KEY);
	} catch {
		// ignore
	}
	useWizardStore.setState({ ...initialWizardState, platform: detectPlatform() });
}

export function detectPlatform(): "windows" | "unix" {
	if (typeof navigator === "undefined") return "unix";
	return /win/i.test(navigator.platform) ? "windows" : "unix";
}

/** The browser preview stands in for an install so the later steps are reachable. */
const SYNTHETIC: DetectedRuntime = {
	version: "0.1.0 (synthetic)",
	source: "synthetic",
	path: null,
	models: 1,
	expected: "",
};

function toDetected(status: EngineStatus | null): DetectedRuntime | null {
	if (!status) return null;
	return {
		version: status.version,
		source: status.source ?? "未知来源",
		path: status.path,
		models: status.modelCount,
		expected: status.expected,
	};
}

/** Browser preview only: `?runtime=missing` walks the uninstalled path. */
function previewMissing(): boolean {
	if (typeof window === "undefined") return false;
	return new URLSearchParams(window.location.search).get("runtime") === "missing";
}

interface WizardStore extends WizardState {
	/** Convenience: the platform the wizard should offer an install command for. */
	platform: "windows" | "unix";
	runDetection: () => Promise<void>;
	beginDownload: () => void;
	acceptInstalled: () => void;
	resolveProvider: (configured: boolean) => void;
	advanceOptional: () => void;
	readApproval: (reload: boolean) => Promise<void>;
	setApprovalMode: (mode: ApprovalMode) => void;
	finish: () => Promise<void>;
	retry: () => void;
	goBack: () => void;
	copyInstallCommand: (command: string) => void;
}

/** Read the engine verdict and turn it into the step that verdict deserves. */
function stepForDetection(state: WizardState): WizardState {
	const { verdict, status, message } = useEngineStore.getState();
	if (verdict === "preview") {
		return previewMissing() ? detectionFailed(state) : detectionSucceeded(state, SYNTHETIC);
	}
	if (verdict === "missing") return detectionFailed(state);
	if (verdict === "unavailable") {
		return fail({ ...state, failedStep: "detecting" }, message ?? "无法读取引擎状态。");
	}
	const runtime = toDetected(status);
	if (!runtime) return fail({ ...state, failedStep: "detecting" }, "引擎状态不完整。");
	return verdict === "version-mismatch"
		? versionMismatch(state, runtime)
		: detectionSucceeded(state, runtime);
}

export const useWizardStore = create<WizardStore>()((set, get) => ({
	...initialWizardState,
	platform: detectPlatform(),

	runDetection: async () => {
		set({ step: "detecting", error: null, failedStep: null });
		try {
			// Always a fresh look: "重新检测" has to see an engine installed a
			// moment ago, which the host's discovery cache would otherwise hide.
			await useEngineStore.getState().redetect();
			set(stepForDetection);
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
				if (!version) throw new Error("无法确定要下载的 AI 引擎版本。");
				await downloadRuntime(version);
				set((state) => beginVerifying(state));
				// Detection re-runs so the wizard shows the runtime it just got,
				// rather than trusting the download's word for it: the download
				// verified the bytes, not that they run.
				await useEngineStore.getState().redetect();
				set((state) => stepForVerification(state));
			} catch (error) {
				const message = error instanceof Error ? error.message : String(error);
				set((current) => fail(current, message));
				// A failed download retries from detection: the file may be partly
				// there, and re-detecting is what tells the truth about it.
				set((current) => ({ ...current, failedStep: "missing" }));
			}
		})();
	},

	acceptInstalled: () => {
		set((state) => acceptInstalled(state));
	},

	resolveProvider: (configured) => {
		set((state) => providerResolved(state, configured));
	},

	advanceOptional: () => {
		set(advanceOptionalStep);
		if (get().step === "choosing-mode") void get().readApproval(get().approvalPhase === "failed");
	},

	readApproval: async (reload) => {
		if (get().step !== "choosing-mode" || get().approvalPhase === "saving") return;
		set({ approvalPhase: "loading", error: null });
		const reading = get();
		try {
			const store = useApprovalPolicyStore.getState();
			if (reload) await store.reload();
			else await store.ensureLoaded();
			if (get() !== reading) return;
			const mode = confirmedMode();
			if (!mode) throw new Error(READ_ERROR);
			const edited = reading.originalMode && reading.approvalMode !== reading.originalMode;
			set({
				originalMode: mode,
				approvalMode: edited ? reading.approvalMode : mode,
				approvalPhase: "ready",
			});
		} catch {
			if (get() === reading) set({ approvalPhase: "failed", error: READ_ERROR });
		}
	},

	setApprovalMode: (mode) => {
		set((state) => chooseApprovalMode(state, mode));
	},

	finish: async () => {
		const before = get();
		const next = finishChoosingMode(before);
		if (next === before) return;
		if (confirmedMode() !== before.originalMode) {
			set({ approvalPhase: "failed", error: READ_ERROR });
			return;
		}
		const effect = effectFor(next);
		if (effect?.kind === "write-approval-mode") {
			set(next);
			const saving = get();
			try {
				await useApprovalPolicyStore.getState().setMode(effect.mode);
				if (get() !== saving) return;
				// The store also reports failed writes via error without rejecting.
				if (confirmedMode() !== effect.mode) throw new Error(SAVE_ERROR);
			} catch {
				if (get() === saving) set({ approvalPhase: "failed", error: SAVE_ERROR });
				return;
			}
		}
		markCompleted();
		set({ step: "done", approvalPhase: "ready", originalMode: next.approvalMode });
	},

	retry: () => {
		if (get().step === "choosing-mode" && get().approvalPhase === "failed") {
			void get().readApproval(true);
			return;
		}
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

/**
 * What a verified download turned out to be.
 *
 * A download that ends in "still nothing found" is a failure of this step, and
 * retrying it means looking at the machine again — not downloading twice.
 */
function stepForVerification(state: WizardState): WizardState {
	const { verdict, status, message } = useEngineStore.getState();
	if (verdict === "missing" || verdict === "unavailable" || verdict === "preview") {
		return fail(
			{ ...state, failedStep: "detecting" },
			message ?? "下载完成，但没有检测到可用的引擎。",
		);
	}
	const runtime = toDetected(status);
	if (!runtime) return fail({ ...state, failedStep: "detecting" }, "引擎状态不完整。");
	return verdict === "version-mismatch"
		? versionMismatch(state, runtime)
		: verificationPassed(state, runtime);
}
