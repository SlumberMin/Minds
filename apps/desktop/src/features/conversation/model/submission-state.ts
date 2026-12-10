/**
 * Interaction submission state.
 *
 * The runtime blocks on exactly one UI request at a time; the card must not
 * allow a second answer to the same request, and must recover if the answer is
 * rejected (runtime crashed, request no longer pending). That logic is pure and
 * lives here so it is testable without rendering.
 */
import type { UiAnswer, UiRequest } from "@minds/runtime-contract";

/** What the user chose, for the receipt display. */
export type ApprovalOutcome = {
	requestId: string;
	choice: string;
	tool: string;
};

export type SubmissionState =
	| { status: "idle" }
	| { status: "submitting"; requestId: string }
	| { status: "completed"; outcome: ApprovalOutcome }
	| { status: "failed"; requestId: string; message: string };

/** Does an answer match the request it claims to answer? */
export function answerMatches(answer: UiAnswer, request: UiRequest): boolean {
	return answer.requestId === request.requestId;
}

/**
 * Whether the card may accept input: no submission in flight for this request.
 * A failed submission unlocks the card again so the user can retry or skip.
 * A completed submission shows a receipt and does not accept new input.
 */
export function isSubmittable(state: SubmissionState, request: UiRequest): boolean {
	switch (state.status) {
		case "idle":
			return true;
		case "submitting":
			return state.requestId !== request.requestId;
		case "completed":
			return false;
		case "failed":
			return true;
	}
}

export function beginSubmission(state: SubmissionState, request: UiRequest): SubmissionState {
	if (!isSubmittable(state, request)) return state;
	return { status: "submitting", requestId: request.requestId };
}

export function failSubmission(state: SubmissionState, message: string): SubmissionState {
	if (state.status !== "submitting") return state;
	return { status: "failed", requestId: state.requestId, message };
}

export function completeSubmission(outcome: ApprovalOutcome): SubmissionState {
	return { status: "completed", outcome };
}

/** Retry hint for a failed submission, or `null` when there is nothing to show. */
export function retryMessage(state: SubmissionState, request: UiRequest): string | null {
	return state.status === "failed" && state.requestId === request.requestId ? state.message : null;
}

/** The completed outcome, for rendering the receipt. */
export function completedOutcome(state: SubmissionState): ApprovalOutcome | null {
	return state.status === "completed" ? state.outcome : null;
}
