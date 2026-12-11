import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useEffect, useState } from "react";
import { type ApprovalPreview, reviewApproval } from "../../../bridge";
import { DECISION_LABEL } from "../../settings/model/path-rules";
import { useConversationStore } from "../model/conversation-store";
import { BUTTON_DANGER, BUTTON_PRIMARY, BUTTON_SECONDARY } from "./interaction-styles";

/** Chinese wording for the runtime's approval labels; unknown text passes through. */
function zhChoice(label: string): string {
	if (label === "Approve") return "批准";
	if (label === "Deny") return "拒绝";
	const session = /^Approve (.+) for this session$/.exec(label);
	if (session) return `本会话内总是允许 ${session[1]}`;
	return label;
}

export function ApprovalBody({
	request,
	busy,
	onAnswer,
}: {
	request: Extract<UiRequest, { kind: "approval" }>;
	busy: boolean;
	onAnswer: (answer: UiAnswer, choiceLabel: string) => Promise<void>;
}) {
	const sessionId = useConversationStore((state) => state.sessionId);
	const [preview, setPreview] = useState<ApprovalPreview | null>(null);

	// Preview the host's verdict; the real decision happens when the answer leaves.
	useEffect(() => {
		if (!sessionId) {
			setPreview(null);
			return;
		}
		let cancelled = false;
		void reviewApproval(sessionId, request.requestId)
			.then((result) => {
				if (!cancelled) setPreview(result);
			})
			.catch(() => {
				if (!cancelled) setPreview(null);
			});
		return () => {
			cancelled = true;
		};
	}, [sessionId, request.requestId]);

	const verdicts = new Map(
		(preview?.paths ?? []).map((verdict) => [`${verdict.access}:${verdict.path}`, verdict]),
	);
	const blocked = preview?.blockedChoices ?? [];
	const firstApprove = request.choices.findIndex((choice) => choice.intent !== "deny");

	return (
		<div className="pl-8.5">
			<p className="mt-1 text-2xs text-muted-foreground">
				工具 <span className="font-mono text-foreground">{request.tool}</span>
				{request.confidence === "partial" && "（未能确认是哪个工具调用）"}
			</p>
			{request.paths.length > 0 && (
				<ul className="mt-2 space-y-0.5 rounded-md bg-code px-2.5 py-1.5">
					{request.paths.map((path) => {
						const verdict = verdicts.get(`${path.access}:${path.path}`);
						return (
							<li key={`${path.access}:${path.path}`} className="font-mono text-2xs break-all">
								<span
									className={path.access === "write" ? "text-destructive" : "text-muted-foreground"}
								>
									{path.access === "write" ? "写" : "读"}
								</span>{" "}
								{path.path}
								{verdict && (
									<span
										className={
											verdict.decision === "deny"
												? "ml-1.5 font-sans text-destructive"
												: "ml-1.5 font-sans text-muted-foreground"
										}
									>
										{verdict.rule ? `命中 ${verdict.rule}：` : "未命中规则："}
										{DECISION_LABEL[verdict.decision]}
									</span>
								)}
							</li>
						);
					})}
				</ul>
			)}
			{blocked.length > 0 && (
				<p role="note" className="mt-2 text-2xs leading-relaxed text-destructive">
					你的路径规则拒绝其中至少一条，批准选项已禁用；AI 引擎仍在等你选择，Minds 不会替你放行。
				</p>
			)}
			{/* No separate "skip": the runtime's choices include a denial. */}
			<div className="mt-3 flex flex-wrap items-center justify-end gap-2">
				{request.choices.map((choice, index) => (
					<button
						key={choice.id}
						type="button"
						// Disabled by the host's own list, never by position or by guessing
						// intent here: which choice is refused is the host's call.
						disabled={busy || blocked.includes(choice.id)}
						// Emphasis only: a denial reads destructive, the runtime's first
						// approve reads primary. Enablement is decided above.
						className={
							choice.intent === "deny"
								? BUTTON_DANGER
								: index === firstApprove
									? BUTTON_PRIMARY
									: BUTTON_SECONDARY
						}
						onClick={() =>
							void onAnswer(
								{ kind: "choice", requestId: request.requestId, value: choice.id },
								zhChoice(choice.label),
							)
						}
					>
						{zhChoice(choice.label)}
					</button>
				))}
			</div>
		</div>
	);
}
