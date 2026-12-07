import type { UiAnswer, UiRequest } from "@minds/runtime-contract";
import { InteractionActions } from "./interaction-actions";

type FormRequest = Extract<UiRequest, { kind: "form" }>;

interface FormInteractionProps {
	request: FormRequest;
	busy: boolean;
	onAnswer: (answer: UiAnswer) => void;
}

/**
 * A `form` request carries a complete HTML `<form>`.
 *
 * Rendering it is deliberately not done here (ADR-0008): model-produced HTML is
 * an injection surface, and the runtime rejects any submitted `data` that does
 * not satisfy the form's own constraints (`required`, `min`/`max`, `pattern`,
 * …) — it does not offer a round to correct a bad answer. Guessing at values
 * would therefore either be unsafe or silently fail the tool call.
 *
 * The protocol requires a host without a form renderer to answer `cancelled`,
 * so that is what this does, and the card says so instead of pretending.
 * A real renderer + validator is tracked as a follow-up to B4.
 */
export function FormInteraction({ request, busy, onAnswer }: FormInteractionProps) {
	return (
		<>
			<p className="mt-2 text-2xs leading-relaxed text-muted-foreground">
				这条请求携带一张 HTML 表单，Minds 还没有安全的表单渲染器，因此只能跳过。 跳过会让 Runtime
				收到取消，而不是伪造答案。
			</p>
			<InteractionActions
				requestId={request.requestId}
				canSubmit={false}
				busy={busy}
				submitLabel="提交"
				hint="表单渲染器尚未实现"
				onSubmit={() => undefined}
				onAnswer={onAnswer}
			/>
		</>
	);
}
