import { describe, expect, it } from "vitest";
import {
	acceptInstalled,
	advanceOptionalStep,
	beginObtaining,
	beginVerifying,
	canGoBack,
	chooseApprovalMode,
	detectionFailed,
	detectionSucceeded,
	effectFor,
	fail,
	finishChoosingMode,
	goBack,
	initialWizardState,
	providerResolved,
	reportProgress,
	requiresExtraConfirmation,
	retry,
	stepOrdinal,
	verificationPassed,
	versionMismatch,
	type WizardState,
} from "./wizard-state";

const RUNTIME = {
	version: "19.4.6",
	source: "system-path",
	path: "/usr/local/bin/omp",
	models: 2,
	expected: "19.4.6",
};

describe("wizard state machine", () => {
	it("starts by detecting and asks for a detection effect", () => {
		expect(initialWizardState.step).toBe("detecting");
		expect(effectFor(initialWizardState)).toEqual({ kind: "detect" });
	});

	it("short-circuits to provider setup when a runtime is found", () => {
		const state = detectionSucceeded(initialWizardState, RUNTIME);
		expect(state.step).toBe("configuring");
		expect(state.detected).toEqual(RUNTIME);
	});

	it("moves to the install step when nothing is found", () => {
		const state = detectionFailed(initialWizardState);
		expect(state.step).toBe("missing");
		expect(state.detected).toBeNull();
	});

	it("tracks download progress and clamps it", () => {
		const downloading = beginObtaining(detectionFailed(initialWizardState));
		expect(effectFor(downloading)).toEqual({ kind: "download-runtime" });

		expect(reportProgress(downloading, 0.4).progress).toBe(0.4);
		expect(reportProgress(downloading, 2).progress).toBe(1);
		expect(reportProgress(downloading, -1).progress).toBe(0);
	});

	it("ignores progress outside the obtaining step", () => {
		const detecting = initialWizardState;
		expect(reportProgress(detecting, 0.5)).toBe(detecting);
	});

	it("verifies a download, says it installed, then goes on to provider setup", () => {
		const verifying = beginVerifying(beginObtaining(detectionFailed(initialWizardState)));
		expect(verifying.step).toBe("verifying");

		const passed = verificationPassed(verifying, RUNTIME);
		expect(passed.step).toBe("installed");
		expect(passed.detected).toEqual(RUNTIME);
		expect(stepOrdinal(passed)).toBe(1);
		expect(goBack(passed).step).toBe("detecting");

		const accepted = acceptInstalled(passed);
		expect(accepted.step).toBe("configuring");
		expect(acceptInstalled(initialWizardState)).toBe(initialWizardState);
	});

	it("stops at version-mismatch for an engine outside the locked range", () => {
		const old = { ...RUNTIME, version: "18.0.0" };
		const state = versionMismatch(initialWizardState, old);
		expect(state.step).toBe("version-mismatch");
		expect(state.detected).toEqual(old);
		expect(effectFor(state)).toBeNull();
		expect(canGoBack(state)).toBe(true);
		expect(goBack(state).step).toBe("detecting");
		expect(beginObtaining(state).step).toBe("obtaining");
	});

	it("keeps a changed mode pending until the host acknowledges it", () => {
		let state: WizardState = detectionSucceeded(initialWizardState, RUNTIME);
		state = providerResolved(state, true);
		expect(state.step).toBe("preferences");
		state = advanceOptionalStep(state);
		expect(state.step).toBe("capabilities");
		expect(effectFor(state)).toBeNull();
		state = advanceOptionalStep(state);
		expect(state.step).toBe("choosing-mode");
		state = chooseApprovalMode(
			{ ...state, originalMode: "ask-before-write", approvalPhase: "ready" },
			"read-only",
		);
		state = finishChoosingMode(state);
		expect(state.step).toBe("choosing-mode");
		expect(state.approvalPhase).toBe("saving");
		expect(canGoBack(state)).toBe(false);
		expect(chooseApprovalMode(state, "yolo")).toBe(state);
		expect(finishChoosingMode(state)).toBe(state);
		expect(effectFor(state)).toEqual({ kind: "write-approval-mode", mode: "read-only" });
	});

	it("defaults to ask-before-write, never to yolo", () => {
		expect(initialWizardState.approvalMode).toBe("ask-before-write");
	});

	it("requires a second confirmation only for yolo", () => {
		expect(requiresExtraConfirmation("yolo")).toBe(true);
		expect(requiresExtraConfirmation("read-only")).toBe(false);
		expect(requiresExtraConfirmation("ask-before-write")).toBe(false);
	});

	it("retries the exact step that failed", () => {
		const downloading = beginObtaining(detectionFailed(initialWizardState));
		const failed = fail(downloading, "network down");
		expect(failed.step).toBe("error");
		expect(failed.failedStep).toBe("obtaining");

		const retried = retry(failed);
		expect(retried.step).toBe("obtaining");
		expect(retried.error).toBeNull();
		expect(retried.progress).toBe(0);
	});

	it("keeps the first failed step through repeated failures", () => {
		const failed = fail(
			beginVerifying(beginObtaining(detectionFailed(initialWizardState))),
			"bad hash",
		);
		expect(failed.failedStep).toBe("verifying");
		expect(fail(failed, "still bad").failedStep).toBe("verifying");
	});

	it("navigates back one step at a time", () => {
		const configuring = detectionSucceeded(initialWizardState, RUNTIME);
		expect(goBack(configuring).step).toBe("detecting");

		const preferences = providerResolved(configuring, false);
		const capabilities = advanceOptionalStep(preferences);
		const choosing = advanceOptionalStep(capabilities);
		expect(goBack(choosing)).toEqual(capabilities);
		expect(goBack(capabilities)).toEqual(preferences);
		expect(goBack(preferences)).toEqual(configuring);

		const missing = detectionFailed(initialWizardState);
		expect(goBack(missing).step).toBe("detecting");
	});

	it("does not go back from terminal steps", () => {
		expect(canGoBack(initialWizardState)).toBe(false);
		expect(goBack(initialWizardState)).toBe(initialWizardState);
		const done = finishChoosingMode({
			...initialWizardState,
			step: "choosing-mode",
			originalMode: "ask-before-write",
			approvalPhase: "ready",
		});
		expect(done.step).toBe("done");
		expect(effectFor(done)).toBeNull();
		expect(canGoBack(done)).toBe(false);
		expect(goBack(done)).toBe(done);
	});

	it("numbers the five user-visible steps and waits for the original policy", () => {
		expect(stepOrdinal(initialWizardState)).toBe(1);
		expect(stepOrdinal(beginObtaining(detectionFailed(initialWizardState)))).toBe(1);
		expect(stepOrdinal(detectionSucceeded(initialWizardState, RUNTIME))).toBe(2);
		const preferences = providerResolved(initialWizardState, true);
		const capabilities = advanceOptionalStep(preferences);
		const choosing = advanceOptionalStep(capabilities);
		expect(stepOrdinal(preferences)).toBe(3);
		expect(stepOrdinal(capabilities)).toBe(4);
		expect(stepOrdinal(choosing)).toBe(5);
		expect(finishChoosingMode(preferences)).toBe(preferences);
		expect(finishChoosingMode(choosing)).toBe(choosing);
		const failed = finishChoosingMode({ ...choosing, approvalPhase: "failed" });
		expect(failed.step).toBe("choosing-mode");
		expect(effectFor(failed)).toBeNull();
	});

	it("reports the failed step's ordinal while in error", () => {
		const failed = fail(
			providerResolved(detectionSucceeded(initialWizardState, RUNTIME), true),
			"boom",
		);
		expect(failed.failedStep).toBe("preferences");
		expect(stepOrdinal(failed)).toBe(3);
	});

	it("only emits a write effect at the end", () => {
		const midway = providerResolved(detectionSucceeded(initialWizardState, RUNTIME), true);
		expect(effectFor(midway)).toBeNull();
	});

	it("offers no effect for terminal error and missing states", () => {
		expect(effectFor(fail(initialWizardState, "x"))).toBeNull();
		expect(effectFor(detectionFailed(initialWizardState))).toBeNull();
	});
});
