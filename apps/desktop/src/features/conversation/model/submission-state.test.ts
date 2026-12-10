import type { UiRequest } from "@minds/runtime-contract";
import { describe, expect, it } from "vitest";
import {
	answerMatches,
	beginSubmission,
	completeSubmission,
	failSubmission,
	isSubmittable,
	retryMessage,
} from "./submission-state";

const APPROVAL: UiRequest = {
	kind: "approval",
	requestId: "r1",
	title: "Allow tool: shell",
	tool: "shell",
	callId: null,
	choices: [],
	paths: [],
	confidence: "exact",
};

const OTHER: UiRequest = { ...APPROVAL, requestId: "r2" };

describe("submission state", () => {
	it("starts idle and submittable", () => {
		expect(isSubmittable({ status: "idle" }, APPROVAL)).toBe(true);
	});

	it("blocks a second answer while submitting", () => {
		const state = beginSubmission({ status: "idle" }, APPROVAL);
		expect(state).toEqual({ status: "submitting", requestId: "r1" });
		expect(isSubmittable(state, APPROVAL)).toBe(false);
	});

	it("does not block a different request", () => {
		const state = { status: "submitting", requestId: "r1" } as const;
		expect(isSubmittable(state, OTHER)).toBe(true);
	});

	it("reopens the card after a failure so the user can retry", () => {
		const submitting = beginSubmission({ status: "idle" }, APPROVAL);
		const failed = failSubmission(submitting, "runtime crashed");
		expect(isSubmittable(failed, APPROVAL)).toBe(true);
		expect(retryMessage(failed, APPROVAL)).toBe("runtime crashed");
	});

	it("keeps the failure message scoped to its request", () => {
		const failed = { status: "failed", requestId: "r1", message: "boom" } as const;
		expect(retryMessage(failed, OTHER)).toBeNull();
	});

	it("cannot begin a submission twice", () => {
		const first = beginSubmission({ status: "idle" }, APPROVAL);
		const second = beginSubmission(first, APPROVAL);
		expect(second).toBe(first);
	});

	it("ignores a failure reported for a different state", () => {
		const idle = { status: "idle" } as const;
		expect(failSubmission(idle, "boom")).toBe(idle);
	});

	it("returns to completed state with outcome after success", () => {
		const outcome = { requestId: "r1", choice: "已批准", tool: "shell" };
		expect(completeSubmission(outcome)).toEqual({ status: "completed", outcome });
	});

	it("compares answers to requests by request id", () => {
		expect(answerMatches({ kind: "confirm", requestId: "r1", value: true }, APPROVAL)).toBe(true);
		expect(answerMatches({ kind: "confirm", requestId: "r2", value: true }, APPROVAL)).toBe(false);
	});
});
