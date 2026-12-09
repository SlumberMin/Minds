import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useCallback, useEffect, useState } from "react";
import { runHooks } from "../../../bridge";
import { useHooksStore } from "../../settings/model/hooks-store";
import { DECISION_LABEL, effectiveDecision, evaluate } from "../../settings/model/path-rules";
import { usePathRulesStore } from "../../settings/model/path-rules-store";
import { savedApprovalMode } from "../../setup/model/wizard-store";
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

/** The runtime's deadline, shown so a timeout is never a surprise. */
function TimeoutHint({ timeoutMs }: { timeoutMs: number }) {
	const seconds = Math.round(timeoutMs / 1000);
	return (
		<p className="mt-1 text-2xs text-muted-foreground">
			超时后 AI 引擎会自动选择默认选项（{seconds} 秒）
		</p>
	);
}

/**
 * Card for the request the runtime is currently blocked on.
 *
 * Every variant can be answered and skipped. Submission is guarded by
 * `submission-state` so a double click cannot answer twice, and a rejected
 * answer unlocks the card with a retry hint instead of leaving it spinning.
 */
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
		<section
			aria-label="需要你处理"
			className="minds-enter rounded-xl border border-border bg-card p-3.5"
		>
			<h3 className="text-sm font-medium">
				{request.kind === "open-url" ? "需要你在浏览器里完成" : request.title}
			</h3>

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
									className="minds-pressable w-full rounded-md border border-border px-3 py-1.5 text-left text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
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
							className="minds-pressable rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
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
							className="minds-pressable rounded-md bg-primary px-3 py-1.5 text-xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
							onClick={() =>
								void answer({ kind: "confirm", requestId: request.requestId, value: true })
							}
						>
							确认
						</button>
						<button
							type="button"
							disabled={busy}
							className="minds-pressable rounded-md border border-border px-3 py-1.5 text-xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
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

			{request.kind === "open-url" && (
				<OpenUrlBody request={request} busy={busy} onAnswer={(value) => void answer(value)} />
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
	const ruleSet = usePathRulesStore((state) => state.set);
	const matchOptions = usePathRulesStore((state) => state.matchOptions);
	const ensureLoaded = usePathRulesStore((state) => state.ensureLoaded);
	const hooks = useHooksStore((state) => state.hooks);
	const ensureHooksLoaded = useHooksStore((state) => state.ensureLoaded);
	const [hookVerdict, setHookVerdict] = useState<{ blocked: boolean; reason: string | null }>({
		blocked: false,
		reason: null,
	});
	const [checking, setChecking] = useState(false);

	useEffect(() => {
		void ensureLoaded();
		ensureHooksLoaded();
	}, [ensureLoaded, ensureHooksLoaded]);

	// Hooks run before the answer is offered. Until they finish, every choice
	// is disabled so the user cannot approve something a hook is about to deny.
	useEffect(() => {
		let cancelled = false;
		setChecking(true);
		void runHooks(hooks, {
			event: "permission-request",
			tool: request.tool,
			callId: request.callId ?? undefined,
			paths: request.paths.map((entry) => ({ access: entry.access, path: entry.path })),
		}).then((report) => {
			if (cancelled) return;
			const first = report.verdicts.find((verdict) => verdict.decision === "deny");
			setHookVerdict({ blocked: report.blocked, reason: first?.reason ?? null });
			setChecking(false);
		});
		return () => {
			cancelled = true;
		};
	}, [hooks, request.callId, request.paths, request.tool]);

	// Shown while the hook process runs, so a slow script reads as deliberate
	// work instead of a frozen card (research 07 F9).
	const hookStatus = hooks.find(
		(hook) =>
			hook.event === "permission-request" &&
			(!hook.matcher || hook.matcher === "*" || hook.matcher.split("|").includes(request.tool)),
	)?.statusMessage;

	// What the user's own table says about each path the runtime named. It is
	// annotation only: OMP decides whether it asks, and Minds neither approves
	// nor refuses on the user's behalf.
	const mode = savedApprovalMode();
	const verdicts = request.paths.map((entry) => {
		if (!matchOptions) return null;
		const { decision, rule } = evaluate(ruleSet, entry.path, entry.access, matchOptions);
		return { entry, rule, decision: effectiveDecision(mode, entry.access, decision) };
	});
	const pathDenied = verdicts.some((verdict) => verdict?.decision === "deny");
	const denied = pathDenied || hookVerdict.blocked;

	return (
		<>
			<p className="mt-1 text-2xs text-muted-foreground">
				工具 <span className="font-mono">{request.tool}</span>
				{request.confidence === "partial" && "（未能确认是哪个工具调用）"}
			</p>
			{checking && hookStatus && (
				<p role="status" className="mt-1 text-2xs text-muted-foreground">
					{hookStatus}
				</p>
			)}
			{request.paths.length > 0 && (
				<ul className="mt-2 space-y-0.5">
					{request.paths.map((path, index) => {
						const verdict = verdicts[index];
						return (
							<li key={`${path.access}:${path.path}`} className="font-mono text-2xs">
								<span className="text-muted-foreground">
									{path.access === "write" ? "写" : "读"}
								</span>{" "}
								{path.path}
								{verdict && (
									<span
										className={
											verdict.decision === "deny"
												? "ml-1.5 text-destructive"
												: "ml-1.5 text-muted-foreground"
										}
									>
										{verdict.rule ? `命中 ${verdict.rule.path}：` : "未命中规则："}
										{DECISION_LABEL[verdict.decision]}
									</span>
								)}
							</li>
						);
					})}
				</ul>
			)}
			{denied && (
				<p role="note" className="mt-2 text-2xs text-destructive">
					{pathDenied ? "你的路径规则拒绝其中至少一条。" : "钩子拒绝了这个操作。"}
					批准选项已禁用；AI 引擎仍在等你选择，Minds 不会替你放行。
					{hookVerdict.reason ? ` 原因：${hookVerdict.reason}` : ""}
				</p>
			)}
			<div className="mt-3 flex flex-wrap items-center gap-2">
				{request.choices.map((choice, index) => {
					// Disable by meaning, not by position. The real write-approval
					// frame has two approves and one deny; a deny moved to the front
					// must stay live, and an unknown label must not be treated as a
					// safe refusal. Anything that is not an explicit deny is blocked
					// once the user's own rules forbid the operation.
					const blocked = denied && choice.intent !== "deny";
					return (
						<button
							key={choice.id}
							type="button"
							disabled={busy || checking || blocked}
							// Visual emphasis follows the runtime's first choice; which
							// buttons are enabled is decided by intent above, not here.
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
					);
				})}
				{/* No separate "skip": the runtime's own choices already include a
				    denial for approvals, and a second way to refuse with a different
				    answer shape would be ambiguous. */}
			</div>
		</>
	);
}

/**
 * A login or device flow: send the user to a URL, then confirm they are done.
 *
 * The runtime is blocked on this answer, which is why it is a card and not a
 * notice. Two links are offered when the runtime supplies both: the full URL is
 * the one to copy, `launchUrl` is the short loopback form that survives a long
 * query string.
 */
function OpenUrlBody({
	request,
	busy,
	onAnswer,
}: {
	request: Extract<UiRequest, { kind: "open-url" }>;
	busy: boolean;
	onAnswer: (answer: UiAnswer) => void;
}) {
	const [opened, setOpened] = useState(false);
	const target = request.launchUrl ?? request.url;

	return (
		<div className="mt-2 space-y-2">
			{request.instructions && (
				<p className="text-2xs leading-relaxed text-muted-foreground">{request.instructions}</p>
			)}
			<p className="font-mono text-2xs break-all text-muted-foreground">{request.url}</p>
			<div className="flex flex-wrap items-center gap-2">
				<button
					type="button"
					className="rounded-md bg-primary px-3 py-1 text-2xs text-primary-foreground hover:opacity-90 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={() => {
						// `window.open` is what the webview allows; a bare anchor would
						// navigate the app itself away from its own UI.
						window.open(target, "_blank", "noopener,noreferrer");
						setOpened(true);
					}}
				>
					打开浏览器
				</button>
				<button
					type="button"
					className="rounded-md border border-border px-2.5 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={() => void navigator.clipboard.writeText(request.url)}
				>
					复制链接
				</button>
				<button
					type="button"
					disabled={busy || !opened}
					title={opened ? undefined : "先在浏览器里完成，再告诉我"}
					className="rounded-md border border-border px-2.5 py-1 text-2xs hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-40"
					onClick={() => onAnswer({ kind: "open-url", requestId: request.requestId })}
				>
					我已完成
				</button>
			</div>
		</div>
	);
}
