import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useState } from "react";
import { InteractionActions } from "./interaction-actions";

type AskRequest = Extract<UiRequest, { kind: "ask" }>;
type FormRequest = Extract<UiRequest, { kind: "form" }>;

interface MultiFieldInteractionProps {
	request: AskRequest | FormRequest;
	busy: boolean;
	onAnswer: (answer: UiAnswer) => void;
}

/**
 * `ask` and `form` both collect one answer string per prompt. The runtime
 * expects answers positionally for `ask` and by field name for `form`, so this
 * component keeps one value list and converts at submit time.
 */
export function MultiFieldInteraction({ request, busy, onAnswer }: MultiFieldInteractionProps) {
	const labels = request.kind === "ask" ? request.questions : request.fields;
	// Keyed by requestId upstream, so initial state is always for this request.
	const [values, setValues] = useState<string[]>(() => labels.map(() => ""));

	const setAt = (index: number, value: string): void => {
		setValues((current) => current.map((item, position) => (position === index ? value : item)));
	};

	// Every prompt is optional, but at least one answer keeps "submit" honest;
	// with none filled in the only sensible action is skip.
	const canSubmit = values.some((value) => value.trim().length > 0) && !busy;

	const submit = (): void => {
		if (!canSubmit) return;
		if (request.kind === "ask") {
			onAnswer({ kind: "ask", requestId: request.requestId, answers: values });
			return;
		}
		const record: Record<string, string> = {};
		labels.forEach((label, index) => {
			record[label] = values[index] ?? "";
		});
		onAnswer({ kind: "form", requestId: request.requestId, values: record });
	};

	return (
		<>
			<ul className="mt-2 space-y-2">
				{labels.map((label, index) => (
					<li key={label}>
						<label
							htmlFor={`field-${request.requestId}-${index}`}
							className="block text-2xs text-muted-foreground"
						>
							{label}
						</label>
						<input
							id={`field-${request.requestId}-${index}`}
							type="text"
							value={values[index] ?? ""}
							disabled={busy}
							className="mt-1 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
							onChange={(event) => setAt(index, event.target.value)}
							onKeyDown={(event) => {
								if (event.key === "Enter") {
									event.preventDefault();
									submit();
								}
							}}
						/>
					</li>
				))}
			</ul>

			<InteractionActions
				requestId={request.requestId}
				canSubmit={canSubmit}
				busy={busy}
				submitLabel="提交"
				hint={request.kind === "ask" ? "按顺序回答" : "按字段填写"}
				onSubmit={submit}
				onAnswer={onAnswer}
			/>
		</>
	);
}
