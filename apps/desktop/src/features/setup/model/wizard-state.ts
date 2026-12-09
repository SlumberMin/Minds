/**
 * First-run setup wizard state machine (design doc §12.4, implementation notes §11).
 *
 * Pure and synchronous: each function returns the next state plus the side
 * effect the host should perform. The wizard view renders the state; the store
 * performs the effects. This keeps the happy path, every failure hop and the
 * "retry returns to the step that failed" rule unit-testable without a runtime.
 *
 * Steps:
 *   detecting → (found | missing | version-mismatch) → obtaining? → verifying
 *             → installed? → configuring → choosing-mode → done
 *
 * `found` short-circuits to `configuring`: a machine that already has OMP
 * installed is never asked to install it again. A download this wizard performed
 * stops at `installed` first, so "it installed" and "it was already there" are
 * never confused for each other.
 */

export type ApprovalMode = "read-only" | "ask-before-write" | "yolo";

export type WizardStep =
	| "detecting"
	| "missing"
	| "version-mismatch"
	| "obtaining"
	| "verifying"
	| "installed"
	| "configuring"
	| "choosing-mode"
	| "done"
	| "error";

export interface DetectedRuntime {
	version: string | null;
	/** Where it was found, as the discovery layer reports it. */
	source: string;
	path: string | null;
	/** Models the engine itself reports; zero means nothing is connected yet. */
	models: number;
	/** The version range this build was tested against. */
	expected: string;
}

export interface WizardState {
	step: WizardStep;
	/** Result of the last successful detection, if any. */
	detected: DetectedRuntime | null;
	/** Whether a provider is already configured in the runtime's own config. */
	providerConfigured: boolean;
	approvalMode: ApprovalMode;
	/** The step to return to when the user retries after an error. */
	failedStep: WizardStep | null;
	error: string | null;
	/** Download progress in 0..1 while `obtaining`, `null` when unknown. */
	progress: number | null;
}

export const initialWizardState: WizardState = {
	step: "detecting",
	detected: null,
	providerConfigured: false,
	approvalMode: "ask-before-write",
	failedStep: null,
	error: null,
	progress: null,
};

/**
 * Side effects the host must perform for a given state. Declared as data so the
 * view can show what is happening and the store can execute it faithfully.
 */
export type WizardEffect =
	| { kind: "detect" }
	| { kind: "download-runtime" }
	| { kind: "write-approval-mode"; mode: ApprovalMode };

/** The official one-liner, per platform. Shown, never executed by Minds. */
export function installCommand(platform: "windows" | "unix"): string {
	return platform === "windows"
		? "irm https://omp.sh/install.ps1 | iex"
		: "curl -fsSL https://omp.sh/install.sh | sh";
}

export function effectFor(state: WizardState): WizardEffect | null {
	switch (state.step) {
		case "detecting":
			return { kind: "detect" };
		case "obtaining":
			return { kind: "download-runtime" };
		case "done":
			return { kind: "write-approval-mode", mode: state.approvalMode };
		default:
			return null;
	}
}

/** Detection finished: found short-circuits to provider setup. */
export function detectionSucceeded(state: WizardState, runtime: DetectedRuntime): WizardState {
	return {
		...state,
		step: "configuring",
		detected: runtime,
		error: null,
		failedStep: null,
		progress: null,
	};
}

export function detectionFailed(state: WizardState): WizardState {
	return { ...state, step: "missing", detected: null, error: null, failedStep: null };
}

/** An engine exists, but not the one this build's RPC client was matched to. */
export function versionMismatch(state: WizardState, runtime: DetectedRuntime): WizardState {
	return {
		...state,
		step: "version-mismatch",
		detected: runtime,
		error: null,
		failedStep: null,
		progress: null,
	};
}

/** User chose the managed download. */
export function beginObtaining(state: WizardState): WizardState {
	return { ...state, step: "obtaining", progress: 0, error: null, failedStep: null };
}

export function reportProgress(state: WizardState, progress: number): WizardState {
	if (state.step !== "obtaining") return state;
	const clamped = Math.min(1, Math.max(0, progress));
	return { ...state, progress: clamped };
}

/** Download finished; a probe runs before the runtime is accepted. */
export function beginVerifying(state: WizardState): WizardState {
	return { ...state, step: "verifying", progress: 1, error: null };
}

/**
 * Verification passed: the engine this wizard downloaded runs and answers.
 *
 * It stops here rather than at `configuring` so the user is told the download
 * worked, with the version and path that were just verified.
 */
export function verificationPassed(state: WizardState, runtime: DetectedRuntime): WizardState {
	return { ...state, step: "installed", detected: runtime, error: null, failedStep: null };
}

/** The user has seen what was installed; on to models. */
export function acceptInstalled(state: WizardState): WizardState {
	if (state.step !== "installed") return state;
	return { ...state, step: "configuring", progress: null };
}

/** The provider step: either it is configured, or the user must do it. */
export function providerResolved(state: WizardState, configured: boolean): WizardState {
	return { ...state, providerConfigured: configured, step: "choosing-mode" };
}

export function chooseApprovalMode(state: WizardState, mode: ApprovalMode): WizardState {
	return { ...state, approvalMode: mode };
}

export function finishChoosingMode(state: WizardState): WizardState {
	return { ...state, step: "done" };
}

/** Any failure keeps the originating step so retry is exact. */
export function fail(state: WizardState, message: string): WizardState {
	const failedStep = state.failedStep ?? state.step;
	return { ...state, step: "error", failedStep, error: message, progress: null };
}

export function retry(state: WizardState): WizardState {
	if (state.step !== "error") return state;
	return {
		...state,
		step: state.failedStep ?? "detecting",
		error: null,
		failedStep: null,
		progress: state.failedStep === "obtaining" ? 0 : null,
	};
}

/** Back navigation: one step towards the beginning, never past detection. */
export function goBack(state: WizardState): WizardState {
	switch (state.step) {
		case "configuring":
			return { ...state, step: "detecting" };
		case "choosing-mode":
			return { ...state, step: "configuring" };
		case "missing":
		case "version-mismatch":
		case "obtaining":
		case "verifying":
		case "installed":
			return { ...state, step: "detecting" };
		default:
			return state;
	}
}

/** Can the user go back from here? */
export function canGoBack(state: WizardState): boolean {
	return [
		"missing",
		"version-mismatch",
		"obtaining",
		"verifying",
		"installed",
		"configuring",
		"choosing-mode",
	].includes(state.step);
}

/** Progress indicator: 1-based step number out of the four user-visible steps. */
export function stepOrdinal(state: WizardState): number {
	switch (state.step) {
		case "detecting":
		case "missing":
		case "version-mismatch":
		case "obtaining":
		case "verifying":
		case "installed":
			return 1;
		case "configuring":
			return 2;
		case "choosing-mode":
			return 3;
		case "done":
			return 4;
		case "error":
			return state.failedStep
				? stepOrdinal({ ...state, step: state.failedStep, failedStep: null })
				: 1;
	}
}

/** yolo needs an explicit second confirmation, per the design doc. */
export function requiresExtraConfirmation(mode: ApprovalMode): boolean {
	return mode === "yolo";
}
