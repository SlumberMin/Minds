/**
 * Parsers for the interactions the host exchanges with a runtime: UI requests
 * the runtime raises, the answers the host sends back, and host commands.
 */
import type {
	ApprovalChoice,
	AskAnswer,
	AskQuestion,
	Confidence,
	FormValue,
	HostCommand,
	ImageRef,
	PathAccess,
	UiAnswer,
	UiRequest,
} from "./domain";
import {
	asArray,
	asBoolean,
	asEnum,
	asNullableString,
	asNumber,
	asObject,
	asString,
	asStringArray,
	fail,
	required,
} from "./validate-primitives";

function parseAskQuestion(value: unknown, path: string): AskQuestion {
	const object = asObject(value, path);
	const options = asStringArray(required(object, "options", path), `${path}.options`);
	let recommended: number | null = null;
	if (object.recommended !== null && object.recommended !== undefined) {
		const candidate = asNumber(object.recommended, `${path}.recommended`);
		if (!Number.isInteger(candidate) || candidate < 0 || candidate >= options.length) {
			fail(`${path}.recommended`, "expected an integer index into options");
		}
		recommended = candidate;
	}
	return {
		id: asString(required(object, "id", path), `${path}.id`),
		question: asString(required(object, "question", path), `${path}.question`),
		options,
		multi: asBoolean(required(object, "multi", path), `${path}.multi`),
		recommended,
		header: asNullableString(required(object, "header", path), `${path}.header`),
	};
}

function parseAskAnswer(value: unknown, path: string): AskAnswer {
	const object = asObject(value, path);
	return {
		id: asString(required(object, "id", path), `${path}.id`),
		selectedOptions: asStringArray(
			required(object, "selectedOptions", path),
			`${path}.selectedOptions`,
		),
		customInput: asNullableString(required(object, "customInput", path), `${path}.customInput`),
	};
}

/** Form values are string | number | string[], exactly as HTML submits them. */
function asFormValue(value: unknown, path: string): FormValue {
	if (typeof value === "number") {
		if (!Number.isFinite(value)) fail(path, "expected a finite number");
		return value;
	}
	if (Array.isArray(value)) return asStringArray(value, path);
	return asString(value, path);
}

function asNullableNumber(value: unknown, path: string): number | null {
	if (value === null || value === undefined) return null;
	const n = asNumber(value, path);
	if (n < 0) fail(path, "expected a non-negative number");
	return n;
}

const CONFIDENCES = ["exact", "partial"] as const;
const UI_KINDS = [
	"approval",
	"select",
	"confirm",
	"input",
	"editor",
	"ask",
	"form",
	"open-url",
] as const;
const ANSWER_KINDS = ["choice", "confirm", "text", "ask", "form", "open-url", "cancel"] as const;
const COMMAND_KINDS = ["prompt", "steer", "abort", "answer-ui", "switch-model"] as const;

function parsePathAccess(value: unknown, path: string): PathAccess {
	const object = asObject(value, path);
	return {
		path: asString(required(object, "path", path), `${path}.path`),
		access: asEnum(required(object, "access", path), `${path}.access`, ["read", "write"]),
	};
}

function parseApprovalChoice(value: unknown, path: string): ApprovalChoice {
	const object = asObject(value, path);
	return {
		id: asString(required(object, "id", path), `${path}.id`),
		label: asString(required(object, "label", path), `${path}.label`),
		// Older payloads predate intent; treating them as unknown keeps the
		// conservative "disable when the user's rules deny" behaviour.
		intent:
			object.intent === undefined
				? "unknown"
				: asEnum(object.intent, `${path}.intent`, ["unknown", "approve", "deny"]),
	};
}

export function parseUiRequest(value: unknown, path = "request"): UiRequest {
	const object = asObject(value, path);
	const kind = asEnum(required(object, "kind", path), `${path}.kind`, UI_KINDS);
	const requestId = asString(required(object, "requestId", path), `${path}.requestId`);
	// `open-url` has no title: the runtime's only text for that flow is the
	// instructions and the URL. Reading it up front made the whole script fail to
	// parse, and a rejected script is silently ignored by the replay port — which
	// looks exactly like "the feature does not work".
	const title =
		kind === "open-url" ? "" : asString(required(object, "title", path), `${path}.title`);

	switch (kind) {
		case "approval":
			return {
				kind,
				requestId,
				title,
				tool: asString(required(object, "tool", path), `${path}.tool`),
				callId: asNullableString(required(object, "callId", path), `${path}.callId`),
				choices: asArray(required(object, "choices", path), `${path}.choices`).map(
					(choice, index) => parseApprovalChoice(choice, `${path}.choices[${index}]`),
				),
				paths: asArray(required(object, "paths", path), `${path}.paths`).map((access, index) =>
					parsePathAccess(access, `${path}.paths[${index}]`),
				),
				confidence: asEnum<typeof CONFIDENCES>(
					required(object, "confidence", path),
					`${path}.confidence`,
					CONFIDENCES,
				) as Confidence,
			};
		case "select":
			return {
				kind,
				requestId,
				title,
				choices: asStringArray(required(object, "choices", path), `${path}.choices`),
				timeoutMs: asNullableNumber(required(object, "timeoutMs", path), `${path}.timeoutMs`),
			};
		case "confirm":
			return {
				kind,
				requestId,
				title,
				message: asNullableString(required(object, "message", path), `${path}.message`),
				timeoutMs: asNullableNumber(required(object, "timeoutMs", path), `${path}.timeoutMs`),
			};
		case "input":
			return {
				kind,
				requestId,
				title,
				placeholder: asNullableString(required(object, "placeholder", path), `${path}.placeholder`),
				defaultValue: asNullableString(
					required(object, "defaultValue", path),
					`${path}.defaultValue`,
				),
				secret: asBoolean(required(object, "secret", path), `${path}.secret`),
				timeoutMs: asNullableNumber(required(object, "timeoutMs", path), `${path}.timeoutMs`),
			};
		case "editor":
			return {
				kind,
				requestId,
				title,
				initialText: asNullableString(required(object, "initialText", path), `${path}.initialText`),
				timeoutMs: asNullableNumber(required(object, "timeoutMs", path), `${path}.timeoutMs`),
			};
		case "ask":
			return {
				kind,
				requestId,
				title,
				questions: asArray(required(object, "questions", path), `${path}.questions`).map(
					(question, index) => parseAskQuestion(question, `${path}.questions[${index}]`),
				),
				timeoutMs: asNullableNumber(required(object, "timeoutMs", path), `${path}.timeoutMs`),
			};
		case "form":
			return {
				kind,
				requestId,
				title,
				html: asString(required(object, "html", path), `${path}.html`),
				timeoutMs: asNullableNumber(required(object, "timeoutMs", path), `${path}.timeoutMs`),
			};
		case "open-url":
			// No `title`: the card supplies its own heading, because the runtime's
			// only text for this flow is the instructions and the URL itself.
			return {
				kind,
				requestId,
				url: asString(required(object, "url", path), `${path}.url`),
				launchUrl: asNullableString(required(object, "launchUrl", path), `${path}.launchUrl`),
				instructions: asNullableString(
					required(object, "instructions", path),
					`${path}.instructions`,
				),
			};
	}
}

export function parseUiAnswer(value: unknown, path = "answer"): UiAnswer {
	const object = asObject(value, path);
	const kind = asEnum(required(object, "kind", path), `${path}.kind`, ANSWER_KINDS);
	const requestId = asString(required(object, "requestId", path), `${path}.requestId`);

	switch (kind) {
		case "choice":
		case "text":
			return { kind, requestId, value: asString(required(object, "value", path), `${path}.value`) };
		case "confirm":
			return {
				kind,
				requestId,
				value: asBoolean(required(object, "value", path), `${path}.value`),
			};
		case "ask":
			return {
				kind,
				requestId,
				answers: asArray(required(object, "answers", path), `${path}.answers`).map(
					(answer, index) => parseAskAnswer(answer, `${path}.answers[${index}]`),
				),
			};
		case "open-url":
			// An acknowledgement: the user finished what the URL asked for.
			return { kind, requestId };
		case "form": {
			const data = asObject(required(object, "data", path), `${path}.data`);
			return {
				kind,
				requestId,
				data: Object.fromEntries(
					Object.entries(data).map(([key, entry]) => [
						key,
						asFormValue(entry, `${path}.data.${key}`),
					]),
				),
			};
		}
		case "cancel":
			return { kind, requestId };
	}
}

function parseImageRef(value: unknown, path: string): ImageRef {
	const object = asObject(value, path);
	return {
		source: asString(required(object, "source", path), `${path}.source`),
		mimeType: asNullableString(required(object, "mimeType", path), `${path}.mimeType`),
	};
}

export function parseHostCommand(value: unknown, path = "command"): HostCommand {
	const object = asObject(value, path);
	const kind = asEnum(required(object, "kind", path), `${path}.kind`, COMMAND_KINDS);

	switch (kind) {
		case "prompt":
			return {
				kind,
				text: asString(required(object, "text", path), `${path}.text`),
				images: asArray(required(object, "images", path), `${path}.images`).map((image, index) =>
					parseImageRef(image, `${path}.images[${index}]`),
				),
			};
		case "steer":
			return { kind, text: asString(required(object, "text", path), `${path}.text`) };
		case "abort":
			return { kind };
		case "answer-ui":
			return {
				kind,
				answer: parseUiAnswer(required(object, "answer", path), `${path}.answer`),
			};
		case "switch-model":
			return {
				kind,
				provider: asString(required(object, "provider", path), `${path}.provider`),
				modelId: asString(required(object, "modelId", path), `${path}.modelId`),
			};
	}
}
