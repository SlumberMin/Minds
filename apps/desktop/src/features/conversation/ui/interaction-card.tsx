import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useCallback, useState } from "react";
import {
	beginSubmission,
	completeSubmission,
	failSubmission,
	isSubmittable,
	retryMessage,
	type SubmissionState,
} from "../model/submission-state";
import { AskInteraction } from "./interaction-ask";
import { FormInteraction } from "./interaction-form";
import { TextInteraction } from "./interaction-text";

interface InteractionCardProps {
	request: UiRequest;
	/** Resolves when the runtime accepted the answer; rejects on failure. */
	onAnswer: (answer: UiAnswer) => Promise<void>;
}

/**
 * Inline card for the request the runtime is currently blocked on.
 *
 * Every variant can be answered and skipped. Submission is guarded by
 * `submission-state` so a double click cannot answer twice, and a rejected
 * answer unlocks the card with a retry hint instead of leaving it spinning.
 */
/** The runtime's deadline, shown so a timeout is never a surprise. */
function TimeoutHint({ timeoutMs }: { timeoutMs: number }) {
	const seconds = Math.round(timeoutMs / 1000);
	return (
		<p className="mt-1 text-2xs text-muted-foreground">
			超时后 Runtime 会自行放行默认选项（{seconds} 秒）
		</p>
	);
}

export function InteractionCard({ request, onAnswer }: InteractionCardProps) {
	// Keyed by requestId at the call site, so a new request starts fresh.
	const [submission, setSubmission] = useState<SubmissionState>({ status: "idle" });

	const answer = useCallback(
		async (value: UiAnswer) => {
			setSubmission((current) => beginSubmission(current, request));
			try {
				await onAnswer(value);
				setSubmission(completeSubmission());
			} catch (error) {
				setSubmission((current) =>
					failSubmission(current, error instanceof Error ? error.message : String(error)),
				);
			}
		},
		[onAnswer, request],
	);

	const busy = !isSubmittable(submission, request);
	const failure = retryMessage(submission, request);

	return (
		<section aria-label="需要你处理" className="glass-float rounded-xl border border-border p-3.5">
			<h3 className="text-sm font-medium">{request.title}</h3>

			{request.kind === "approval" && (
				<ApprovalBody request={request} busy={busy} onAnswer={answer} />
			)}

			{request.kind === "select" && (
				<>
					{request.timeoutMs !== null && <TimeoutHint timeoutMs={request.timeoutMs} />}
					<ul className="mt-2 space-y-1">
						{request.choices.map((choice) => (
							<li key={choice}>
								<button
									type="button"
									disabled={busy}
									className="w-full rounded-md border border-border px-3 py-1.5 text-left text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
									onClick={() =>
										void answer({
											kind: "choice",
											requestId: request.requestId,
											value: choice,
										})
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
							className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
							onClick={() => void answer({ kind: "cancel", requestId: request.requestId })}
						>
							跳过
						</button>
					</div>
				</>
			)}

			{request.kind === "confirm" && (
				<>
					{request.timeoutMs !== null && <TimeoutHint timeoutMs={request.timeoutMs} />}
					{request.message && (
						<p className="mt-1 text-2xs leading-relaxed text-muted-foreground">{request.message}</p>
					)}
					<div className="mt-3 flex gap-2">
						<button
							type="button"
							disabled={busy}
							className="rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
							onClick={() =>
								void answer({ kind: "confirm", requestId: request.requestId, value: true })
							}
						>
							确认
						</button>
						<button
							type="button"
							disabled={busy}
							className="rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
							onClick={() =>
								void answer({ kind: "confirm", requestId: request.requestId, value: false })
							}
						>
							取消
						</button>
					</div>
				</>
			)}

			{(request.kind === "input" || request.kind === "editor") && (
				<TextInteraction request={request} busy={busy} onAnswer={(value) => void answer(value)} />
			)}

			{request.kind === "ask" && (
				<AskInteraction request={request} busy={busy} onAnswer={(value) => void answer(value)} />
			)}

			{request.kind === "form" && (
				<FormInteraction request={request} busy={busy} onAnswer={(value) => void answer(value)} />
			)}

			{failure && (
				<p role="alert" className="mt-2 text-2xs text-destructive">
					提交失败：{failure}
				</p>
			)}
		</section>
	);
}

function ApprovalBody({
	request,
	busy,
	onAnswer,
}: {
	request: Extract<UiRequest, { kind: "approval" }>;
	busy: boolean;
	onAnswer: (answer: UiAnswer) => Promise<void>;
}) {
	return (
		<>
			<p className="mt-1 text-2xs text-muted-foreground">
				工具 <span className="font-mono">{request.tool}</span>
				{request.confidence === "partial" && "（未能确认是哪个工具调用）"}
			</p>
			{request.paths.length > 0 && (
				<ul className="mt-2 space-y-0.5">
					{request.paths.map((path) => (
						<li key={`${path.access}:${path.path}`} className="font-mono text-2xs">
							<span className="text-muted-foreground">{path.access === "write" ? "写" : "读"}</span>{" "}
							{path.path}
						</li>
					))}
				</ul>
			)}
			<div className="mt-3 flex flex-wrap items-center gap-2">
				{request.choices.map((choice, index) => (
					<button
						key={choice.id}
						type="button"
						disabled={busy}
						// The runtime's first choice is the primary affordance.
						className={
							index === 0
								? "rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
								: "rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
						}
						onClick={() =>
							void onAnswer({
								kind: "choice",
								requestId: request.requestId,
								value: choice.id,
							})
						}
					>
						{choice.label}
					</button>
				))}
				<button
					type="button"
					disabled={busy}
					className="ml-auto rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
					onClick={() => void onAnswer({ kind: "cancel", requestId: request.requestId })}
				>
					跳过
				</button>
			</div>
		</>
	);
}
