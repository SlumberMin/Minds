// biome-ignore-all lint/suspicious/noArrayIndexKey: questions are positional and fixed by the request
import type { AskAnswer, UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useState } from "react";
import { InteractionActions } from "./interaction-actions";

type AskRequest = Extract<UiRequest, { kind: "ask" }>;

interface AskInteractionProps {
	request: AskRequest;
	busy: boolean;
	onAnswer: (answer: UiAnswer) => void;
}

/**
 * `ask` collects one answer per question. Each question offers its exact
 * option labels plus free text, matching what the runtime will accept: it
 * echoes `selectedOptions` back verbatim and rejects labels it did not offer.
 */
export function AskInteraction({ request, busy, onAnswer }: AskInteractionProps) {
	const [answers, setAnswers] = useState<AskAnswer[]>(() =>
		request.questions.map((question) => ({
			id: question.id,
			selectedOptions: [],
			customInput: null,
		})),
	);

	const update = (index: number, next: Partial<AskAnswer>): void => {
		setAnswers((current) =>
			current.map((answer, position) => (position === index ? { ...answer, ...next } : answer)),
		);
	};

	/** A question is answered when an option is picked or free text is typed. */
	const answered = (answer: AskAnswer): boolean =>
		answer.selectedOptions.length > 0 || (answer.customInput ?? "").trim().length > 0;

	const canSubmit = answers.every(answered) && !busy;

	const submit = (): void => {
		if (!canSubmit) return;
		onAnswer({
			kind: "ask",
			requestId: request.requestId,
			answers: answers.map((answer) => ({
				...answer,
				customInput: answer.customInput?.trim() ? answer.customInput : null,
			})),
		});
	};

	return (
		<>
			<ol className="mt-2 space-y-3">
				{request.questions.map((question, index) => {
					const answer = answers[index];
					if (!answer) return null;
					const groupName = `${request.requestId}-${question.id}`;
					return (
						// Questions are positional and fixed by the request; nothing reorders them.
						<li key={`question-${index}`}>
							<p className="text-sm">{question.question}</p>
							{question.options.length > 0 && (
								<fieldset className="mt-1.5 space-y-1">
									<legend className="sr-only">{question.question}</legend>
									{question.options.map((option) => {
										const checked = answer.selectedOptions.includes(option);
										return (
											<label
												key={option}
												className={
													checked
														? "flex cursor-pointer items-center gap-2 rounded-md border border-primary px-2.5 py-1.5 text-xs"
														: "flex cursor-pointer items-center gap-2 rounded-md border border-border px-2.5 py-1.5 text-xs hover:bg-accent"
												}
											>
												<input
													type={question.multi ? "checkbox" : "radio"}
													name={groupName}
													checked={checked}
													disabled={busy}
													className="size-3.5 accent-primary"
													onChange={() => {
														if (question.multi) {
															update(index, {
																selectedOptions: checked
																	? answer.selectedOptions.filter((item) => item !== option)
																	: [...answer.selectedOptions, option],
															});
														} else {
															// Free text and a fixed option are mutually exclusive.
															update(index, { selectedOptions: [option], customInput: null });
														}
													}}
												/>
												{option}
												{question.recommended === question.options.indexOf(option) && (
													<span className="text-2xs text-muted-foreground">推荐</span>
												)}
											</label>
										);
									})}
								</fieldset>
							)}
							<input
								type="text"
								value={answer.customInput ?? ""}
								disabled={busy}
								placeholder={question.options.length > 0 ? "其他（自行填写）" : "输入回答"}
								aria-label={`${question.question}（自行填写）`}
								className="mt-1.5 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
								onChange={(event) =>
									update(index, {
										customInput: event.target.value,
										// Typing free text clears a single-select choice.
										selectedOptions: question.multi ? answer.selectedOptions : [],
									})
								}
							/>
						</li>
					);
				})}
			</ol>

			<InteractionActions
				requestId={request.requestId}
				canSubmit={canSubmit}
				busy={busy}
				submitLabel="提交"
				hint={answers.length > 1 ? "每个问题都要回答" : undefined}
				onSubmit={submit}
				onAnswer={onAnswer}
			/>
		</>
	);
}
