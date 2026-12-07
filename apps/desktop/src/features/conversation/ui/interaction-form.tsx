import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useMemo, useState } from "react";
import { type FormField, parseRuntimeForm, validateAnswers } from "../model/form-model";
import { InteractionActions } from "./interaction-actions";

type FormRequest = Extract<UiRequest, { kind: "form" }>;

interface FormInteractionProps {
	request: FormRequest;
	busy: boolean;
	onAnswer: (answer: UiAnswer) => void;
}

/**
 * Renders a runtime `form` request.
 *
 * The runtime's HTML is parsed into a typed model and re-rendered with Minds'
 * own controls; the raw markup is never injected (see `form-model.ts`). Answers
 * are validated against the form's own constraints before sending, because the
 * runtime rejects a whole `ask` call for one bad field and offers no round to
 * correct it (ADR-0008).
 */
export function FormInteraction({ request, busy, onAnswer }: FormInteractionProps) {
	const form = useMemo(() => parseRuntimeForm(request.html), [request.html]);
	const [answers, setAnswers] = useState<Record<string, string | string[]>>({});
	const [errors, setErrors] = useState<{ name: string; message: string }[]>([]);

	if (!form) {
		// Nothing renderable: answer `cancelled` rather than let the ask hang. The
		// protocol requires exactly this from a host that cannot render the form.
		return (
			<>
				<p className="mt-2 text-2xs leading-relaxed text-muted-foreground">
					这张表单无法解析，只能跳过。跳过会让 Runtime 收到取消，而不是伪造答案。
				</p>
				<InteractionActions
					requestId={request.requestId}
					canSubmit={false}
					busy={busy}
					submitLabel="提交"
					onSubmit={() => undefined}
					onAnswer={onAnswer}
				/>
			</>
		);
	}

	const set = (name: string, value: string | string[]): void => {
		setAnswers((current) => ({ ...current, [name]: value }));
		setErrors((current) => current.filter((error) => error.name !== name));
	};

	const submit = (): void => {
		const result = validateAnswers(form, answers);
		if (!result.ok) {
			setErrors(result.errors);
			return;
		}
		onAnswer({ kind: "form", requestId: request.requestId, data: result.data });
	};

	const errorFor = (name: string): string | null =>
		errors.find((error) => error.name === name)?.message ?? null;

	return (
		<>
			{form.unsupported.length > 0 && (
				<p className="mt-2 text-2xs text-muted-foreground">
					以下控件暂不支持，已忽略：{form.unsupported.join("、")}
				</p>
			)}
			<div className="mt-2 space-y-3">
				{form.fields.map((field) => (
					<FieldView
						key={field.name}
						field={field}
						value={answers[field.name]}
						error={errorFor(field.name)}
						busy={busy}
						onChange={(value) => set(field.name, value)}
					/>
				))}
			</div>
			<InteractionActions
				requestId={request.requestId}
				canSubmit={!busy}
				busy={busy}
				submitLabel="提交"
				onSubmit={submit}
				onAnswer={onAnswer}
			/>
		</>
	);
}

function FieldView({
	field,
	value,
	error,
	busy,
	onChange,
}: {
	field: FormField;
	value: string | string[] | undefined;
	error: string | null;
	busy: boolean;
	onChange: (value: string | string[]) => void;
}) {
	const inputId = `form-${field.name}`;
	const label = field.kind === "hidden" ? field.name : field.label || field.name;

	const common = error
		? "w-full rounded-md border border-destructive bg-background px-2.5 py-1.5 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
		: "w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring";

	const errorLine = error ? (
		<p role="alert" className="mt-1 text-2xs text-destructive">
			{error}
		</p>
	) : null;

	switch (field.kind) {
		case "hidden":
			return null;
		case "text":
			return (
				<div>
					<label htmlFor={inputId} className="block text-2xs text-muted-foreground">
						{label}
						{field.required && <span className="text-destructive"> *</span>}
					</label>
					<input
						id={inputId}
						type={field.inputType}
						value={typeof value === "string" ? value : ""}
						disabled={busy}
						placeholder={field.placeholder ?? undefined}
						className={`mt-1 ${common}`}
						onChange={(event) => onChange(event.target.value)}
					/>
					{errorLine}
				</div>
			);
		case "textarea":
			return (
				<div>
					<label htmlFor={inputId} className="block text-2xs text-muted-foreground">
						{label}
						{field.required && <span className="text-destructive"> *</span>}
					</label>
					<textarea
						id={inputId}
						rows={4}
						value={typeof value === "string" ? value : ""}
						disabled={busy}
						placeholder={field.placeholder ?? undefined}
						className={`mt-1 resize-y ${common}`}
						onChange={(event) => onChange(event.target.value)}
					/>
					{errorLine}
				</div>
			);
		case "choice": {
			const selected = Array.isArray(value) ? value : value ? [value] : [];
			const other = selected.find(
				(entry) => !field.options.some((option) => option.value === entry),
			);
			return (
				<fieldset>
					<legend className="text-2xs text-muted-foreground">
						{label}
						{field.required && <span className="text-destructive"> *</span>}
					</legend>
					<div className="mt-1 space-y-1">
						{field.options.map((option) => {
							const checked = selected.includes(option.value);
							return (
								<label
									key={option.value}
									className={
										checked
											? "flex cursor-pointer items-center gap-2 rounded-md border border-primary px-2.5 py-1.5 text-xs"
											: "flex cursor-pointer items-center gap-2 rounded-md border border-border px-2.5 py-1.5 text-xs hover:bg-accent"
									}
								>
									<input
										type={field.multiple ? "checkbox" : "radio"}
										name={field.name}
										checked={checked}
										disabled={busy || option.disabled}
										className="size-3.5 accent-primary"
										onChange={() => {
											if (field.multiple) {
												onChange(
													checked
														? selected.filter((entry) => entry !== option.value)
														: [...selected, option.value],
												);
											} else {
												onChange(option.value);
											}
										}}
									/>
									{option.label || option.value}
								</label>
							);
						})}
						{field.allowOther && (
							<input
								type="text"
								value={other ?? ""}
								disabled={busy}
								placeholder="其他（自行填写）"
								aria-label={`${label}（其他）`}
								className={`mt-1 ${common}`}
								onChange={(event) => onChange(event.target.value)}
							/>
						)}
					</div>
					{errorLine}
				</fieldset>
			);
		}
		case "select": {
			const selected = Array.isArray(value) ? value : value ? [value] : [];
			return (
				<div>
					<label htmlFor={inputId} className="block text-2xs text-muted-foreground">
						{label}
						{field.required && <span className="text-destructive"> *</span>}
					</label>
					<select
						id={inputId}
						multiple={field.multiple}
						disabled={busy}
						value={field.multiple ? selected : (selected[0] ?? "")}
						className={`mt-1 ${common}`}
						onChange={(event) => {
							if (field.multiple) {
								onChange(Array.from(event.target.selectedOptions, (option) => option.value));
							} else {
								onChange(event.target.value);
							}
						}}
					>
						{!field.multiple && <option value="">请选择…</option>}
						{field.options.map((option) => (
							<option key={option.value} value={option.value} disabled={option.disabled}>
								{option.label || option.value}
							</option>
						))}
					</select>
					{errorLine}
				</div>
			);
		}
	}
}
