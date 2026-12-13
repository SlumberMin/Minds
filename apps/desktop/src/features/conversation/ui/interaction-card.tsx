import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { Clock } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { memorySessionOverrideEnabled, memorySetSessionOverride } from "../../../bridge/memory";
import { useConversationStore } from "../model/conversation-store";
import {
	type ApprovalOutcome,
	beginSubmission,
	completedOutcome,
	completeSubmission,
	failSubmission,
	isSubmittable,
	retryMessage,
	type SubmissionState,
} from "../model/submission-state";
import { ApprovalReceipt } from "./approval-receipt";
import { ApprovalBody } from "./interaction-approval";
import { AskInteraction } from "./interaction-ask";
import { InteractionCardHeader } from "./interaction-card-header";
import { FormInteraction } from "./interaction-form";
import { OpenUrlBody } from "./interaction-open-url";
import { BUTTON_GHOST, BUTTON_PRIMARY, BUTTON_SECONDARY } from "./interaction-styles";
import { TextInteraction } from "./interaction-text";

/** Memory approval cards have request ids starting with this prefix. */
function isMemoryApproval(requestId: string): boolean {
	return requestId.startsWith("mem-approval-");
}

/** Toggle for "本会话都允许" — auto-approves all future memory cards. */
function SessionOverrideToggle({ requestId }: { requestId: string }) {
	const sessionId = useConversationStore((s) => s.sessionId);
	const [enabled, setEnabled] = useState(false);
	const [busy, setBusy] = useState(true);
	const [error, setError] = useState(false);
	const sync = useCallback(() => {
		if (!sessionId) return;
		let current = true;
		setBusy(true);
		setError(false);
		void memorySessionOverrideEnabled(sessionId, requestId)
			.then(
				(value) => {
					if (current) setEnabled(value);
				},
				() => {
					if (current) setError(true);
				},
			)
			.finally(() => {
				if (current) setBusy(false);
			});
		return () => {
			current = false;
		};
	}, [sessionId, requestId]);
	useEffect(sync, [sync]);

	async function toggle() {
		if (!sessionId || busy) return;
		setBusy(true);
		try {
			await memorySetSessionOverride(sessionId, requestId, !enabled);
			setEnabled(!enabled);
		} catch {
			setError(true);
		} finally {
			setBusy(false);
		}
	}
	if (!sessionId) return null;
	if (error)
		return (
			<p role="alert" className="mt-2 text-2xs text-muted-foreground">
				未能同步记忆设置。
				<button
					type="button"
					className="underline"
					onClick={() => {
						sync();
					}}
				>
					重试
				</button>
			</p>
		);
	return (
		<label className="mt-2 flex items-center gap-2 text-2xs text-muted-foreground">
			<input
				type="checkbox"
				disabled={busy}
				checked={enabled}
				onChange={toggle}
				className="rounded border-border"
			/>
			本会话都允许（自动记住后续提取的内容）
		</label>
	);
}

interface InteractionCardProps {
	request: UiRequest;
	/** Resolves when the runtime accepted the answer; rejects on failure. */
	onAnswer: (answer: UiAnswer) => Promise<void>;
}

/** The runtime's deadline, shown so a timeout is never a surprise. */
function TimeoutHint({ timeoutMs }: { timeoutMs: number }) {
	const seconds = Math.round(timeoutMs / 1000);
	return (
		<p className="mt-1 flex items-center gap-1 text-2xs text-muted-foreground">
			<Clock size={11} strokeWidth={1.75} aria-hidden="true" />
			超时后 AI 引擎会自动选择默认选项（{seconds} 秒）
		</p>
	);
}

/** Whether the host refused an answer, as opposed to the answer failing. */
function isHostRefusal(error: unknown): boolean {
	if (typeof error !== "object" || error === null) return false;
	return (error as { code?: unknown }).code === "approval-denied";
}

/**
 * Card for the request the runtime is currently blocked on.
 * Submission is guarded so a double click cannot answer twice.
 */
export function InteractionCard({ request, onAnswer }: InteractionCardProps) {
	// Keyed by requestId at the call site, so a new request starts fresh.
	const [submission, setSubmission] = useState<SubmissionState>({ status: "idle" });
	const [refused, setRefused] = useState(false);
	// Synchronous in-flight guard: two activations in the same tick both pass
	// the rendered `busy` check before state updates, so the state machine
	// alone cannot stop a duplicate answer.
	const inFlight = useRef(false);

	const answer = useCallback(
		async (value: UiAnswer, choiceLabel?: string) => {
			if (inFlight.current) return;
			inFlight.current = true;
			setSubmission((current) => beginSubmission(current, request));
			try {
				await onAnswer(value);
				const outcome: ApprovalOutcome = {
					requestId: request.requestId,
					choice: choiceLabel ?? "已提交",
					tool: request.kind === "approval" ? request.tool : "",
				};
				setSubmission(completeSubmission(outcome));
			} catch (error) {
				setRefused(isHostRefusal(error));
				setSubmission((current) =>
					failSubmission(current, error instanceof Error ? error.message : String(error)),
				);
			} finally {
				inFlight.current = false;
			}
		},
		[onAnswer, request],
	);

	const busy = !isSubmittable(submission, request);
	const failure = retryMessage(submission, request);
	const outcome = completedOutcome(submission);

	if (outcome) return <ApprovalReceipt outcome={outcome} />;

	return (
		<section
			aria-label="需要你处理"
			aria-busy={busy || undefined}
			className="minds-enter rounded-xl border border-border bg-card p-3.5"
		>
			<InteractionCardHeader request={request} />

			{request.kind === "approval" && (
				<ApprovalBody request={request} busy={busy} onAnswer={answer} />
			)}

			{request.kind === "select" && (
				<div className="pl-8.5">
					{request.timeoutMs !== null && <TimeoutHint timeoutMs={request.timeoutMs} />}
					<ul className="mt-2 space-y-1">
						{request.choices.map((choice) => (
							<li key={choice}>
								<button
									type="button"
									disabled={busy}
									className="minds-pressable w-full rounded-md border border-border px-3 py-1.5 text-left text-xs hover:border-ring hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
									onClick={() =>
										void answer(
											{ kind: "choice", requestId: request.requestId, value: choice },
											choice,
										)
									}
								>
									{choice}
								</button>
							</li>
						))}
					</ul>
					<div className="mt-2 flex justify-end">
						<button
							type="button"
							disabled={busy}
							className={BUTTON_GHOST}
							onClick={() =>
								void answer({ kind: "cancel", requestId: request.requestId }, "已跳过")
							}
						>
							跳过
						</button>
					</div>
				</div>
			)}

			{request.kind === "confirm" && (
				<div className="pl-8.5">
					{request.timeoutMs !== null && <TimeoutHint timeoutMs={request.timeoutMs} />}
					{request.message && (
						<p className="mt-1 text-2xs leading-relaxed text-muted-foreground">{request.message}</p>
					)}
					<div className="mt-3 flex justify-end gap-2">
						<button
							type="button"
							disabled={busy}
							className={BUTTON_SECONDARY}
							onClick={() =>
								void answer(
									{ kind: "confirm", requestId: request.requestId, value: false },
									"已取消",
								)
							}
						>
							取消
						</button>
						<button
							type="button"
							disabled={busy}
							className={BUTTON_PRIMARY}
							onClick={() =>
								void answer(
									{ kind: "confirm", requestId: request.requestId, value: true },
									"已确认",
								)
							}
						>
							确认
						</button>
					</div>
					{isMemoryApproval(request.requestId) && (
						<SessionOverrideToggle key={request.requestId} requestId={request.requestId} />
					)}
				</div>
			)}

			{(request.kind === "input" || request.kind === "editor") && (
				<TextInteraction
					request={request}
					busy={busy}
					onAnswer={(value) => void answer(value, "已提交")}
				/>
			)}

			{request.kind === "ask" && (
				<AskInteraction
					request={request}
					busy={busy}
					onAnswer={(value) => void answer(value, "已回答")}
				/>
			)}

			{request.kind === "form" && (
				<FormInteraction
					request={request}
					busy={busy}
					onAnswer={(value) => void answer(value, "已提交")}
				/>
			)}

			{request.kind === "open-url" && (
				<OpenUrlBody
					request={request}
					busy={busy}
					onAnswer={(value) => void answer(value, "已完成")}
				/>
			)}

			{failure && (
				<p
					role="alert"
					className="minds-shake mt-3 rounded-md border border-destructive/40 px-2.5 py-1.5 text-2xs text-destructive"
				>
					{refused ? `宿主拒绝了这个答复：${failure}` : `提交失败：${failure}`}
				</p>
			)}
		</section>
	);
}
