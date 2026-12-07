import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { useEffect, useRef, useState } from "react";
import { InteractionActions } from "./interaction-actions";

/** The two request variants that collect free-form text. */
type TextRequest = Extract<UiRequest, { kind: "input" | "editor" }>;

interface TextInteractionProps {
	request: TextRequest;
	busy: boolean;
	onAnswer: (answer: UiAnswer) => void;
}

export function TextInteraction({ request, busy, onAnswer }: TextInteractionProps) {
	const initial =
		request.kind === "editor" ? (request.initialText ?? "") : (request.defaultValue ?? "");
	const [text, setText] = useState(initial);
	const inputRef = useRef<HTMLInputElement | null>(null);
	const textareaRef = useRef<HTMLTextAreaElement | null>(null);

	// The card is remounted per request (keyed by requestId upstream), so
	// focusing on mount is enough and there is no reset-on-prop-change effect.
	useEffect(() => {
		if (request.kind === "input") inputRef.current?.focus();
		else textareaRef.current?.focus();
	}, [request.kind]);

	const submit = (): void => {
		const value = text.trim();
		if (value.length === 0 || busy) return;
		onAnswer({ kind: "text", requestId: request.requestId, value: text });
	};

	const isEditor = request.kind === "editor";

	return (
		<>
			{isEditor ? (
				<>
					<label className="sr-only" htmlFor={`editor-${request.requestId}`}>
						{request.title}
					</label>
					<textarea
						id={`editor-${request.requestId}`}
						ref={textareaRef}
						rows={6}
						value={text}
						disabled={busy}
						spellCheck={false}
						className="mt-2 w-full resize-y rounded-md border border-input bg-code px-2.5 py-2 font-mono text-2xs leading-relaxed outline-none focus-visible:ring-2 focus-visible:ring-ring"
						onChange={(event) => setText(event.target.value)}
						onKeyDown={(event) => {
							// Ctrl/Cmd+Enter submits; plain Enter inserts a newline in code.
							if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
								event.preventDefault();
								submit();
							}
						}}
					/>
				</>
			) : (
				<>
					<label className="sr-only" htmlFor={`input-${request.requestId}`}>
						{request.title}
					</label>
					<input
						id={`input-${request.requestId}`}
						ref={inputRef}
						// A runtime `secret` request must not echo on screen.
						type={request.kind === "input" && request.secret ? "password" : "text"}
						value={text}
						disabled={busy}
						placeholder={request.placeholder ?? "输入回答"}
						className="mt-2 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring"
						onChange={(event) => setText(event.target.value)}
						onKeyDown={(event) => {
							if (event.key === "Enter") {
								event.preventDefault();
								submit();
							}
							if (event.key === "Escape") {
								event.preventDefault();
								onAnswer({ kind: "cancel", requestId: request.requestId });
							}
						}}
					/>
				</>
			)}

			<InteractionActions
				requestId={request.requestId}
				canSubmit={text.trim().length > 0}
				busy={busy}
				submitLabel="提交"
				hint={isEditor ? "Ctrl/Cmd + Enter 提交" : "Enter 提交 · Esc 跳过"}
				onSubmit={submit}
				onAnswer={onAnswer}
			/>
		</>
	);
}
