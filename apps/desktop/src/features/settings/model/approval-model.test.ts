import { describe, expect, it } from "vitest";
import type { ApprovalMode } from "../../setup/model/wizard-state";
import { configAgrees, describeApproval, RUNTIME_DEFAULT_MODE, warningFor } from "./approval-model";

const MODES: ApprovalMode[] = ["read-only", "ask-before-write", "yolo"];

describe("approval model", () => {
	it("describes every choice", () => {
		for (const mode of MODES) {
			const described = describeApproval(mode);
			expect(described.label.length).toBeGreaterThan(0);
			expect(described.summary.length).toBeGreaterThan(0);
			expect(described.runtimeMode.length).toBeGreaterThan(0);
		}
	});

	// Both protective choices map to `always-ask`: Minds has no deny-everything
	// equivalent, so "read-only" relies on the UI refusing writes instead.
	it("maps both protective choices onto ask-before-act", () => {
		expect(describeApproval("read-only").runtimeMode).toBe("always-ask");
		expect(describeApproval("ask-before-write").runtimeMode).toBe("always-ask");
	});

	it("marks only yolo as matching the runtime default", () => {
		expect(describeApproval("yolo").sameAsRuntimeDefault).toBe(true);
		expect(describeApproval("read-only").sameAsRuntimeDefault).toBe(false);
		expect(describeApproval("ask-before-write").sameAsRuntimeDefault).toBe(false);
	});

	// The default is verified behaviour, not a guess: OMP auto-approves writes
	// when no flag is passed.
	it("treats yolo as the runtime default", () => {
		expect(RUNTIME_DEFAULT_MODE).toBe("yolo");
	});

	it("warns only when the choice is the permissive one", () => {
		expect(warningFor("yolo")).toContain("不会询问");
		expect(warningFor("read-only")).toBeNull();
		expect(warningFor("ask-before-write")).toBeNull();
	});

	// Minds passes the mode per process and never writes the runtime's config,
	// so the two can legitimately differ — the panel has to say so rather than
	// imply the config value is in force.
	it("reports disagreement between the choice and the runtime config", () => {
		expect(configAgrees("yolo", "yolo")).toBe(true);
		expect(configAgrees("ask-before-write", "yolo")).toBe(false);
		expect(configAgrees("ask-before-write", null)).toBe(false);
	});

	it("knows when a write will be confirmed", () => {
		expect(describeApproval("ask-before-write").asksBeforeWrite).toBe(true);
		expect(describeApproval("read-only").asksBeforeWrite).toBe(true);
		expect(describeApproval("yolo").asksBeforeWrite).toBe(false);
	});
});
