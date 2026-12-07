/**
 * Parsers for the interactions the host exchanges with a runtime: UI requests
 * the runtime raises, the answers the host sends back, and host commands.
 */
import type {
	ApprovalChoice,
	Confidence,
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
	asObject,
	asString,
	asStringArray,
	required,
} from "./validate-primitives";

const CONFIDENCES = ["exact", "partial"] as const;
const UI_KINDS = ["approval", "select", "confirm", "input", "editor", "ask", "form"] as const;
const ANSWER_KINDS = ["choice", "confirm", "text", "ask", "form", "cancel"] as const;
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
	};
}

export function parseUiRequest(value: unknown, path = "request"): UiRequest {
	const object = asObject(value, path);
	const kind = asEnum(required(object, "kind", path), `${path}.kind`, UI_KINDS);
	const requestId = asString(required(object, "requestId", path), `${path}.requestId`);
	const title = asString(required(object, "title", path), `${path}.title`);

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
			};
		case "confirm":
			return {
				kind,
				requestId,
				title,
				message: asNullableString(required(object, "message", path), `${path}.message`),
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
			};
		case "editor":
			return {
				kind,
				requestId,
				title,
				initialText: asNullableString(required(object, "initialText", path), `${path}.initialText`),
			};
		case "ask":
			return {
				kind,
				requestId,
				title,
				questions: asStringArray(required(object, "questions", path), `${path}.questions`),
			};
		case "form":
			return {
				kind,
				requestId,
				title,
				fields: asStringArray(required(object, "fields", path), `${path}.fields`),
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
				answers: asStringArray(required(object, "answers", path), `${path}.answers`),
			};
		case "form": {
			const values = asObject(required(object, "values", path), `${path}.values`);
			return {
				kind,
				requestId,
				values: Object.fromEntries(
					Object.entries(values).map(([key, entry]) => [
						key,
						asString(entry, `${path}.values.${key}`),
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
