/**
 * Parser for the normalised runtime event stream — the single shape the UI
 * consumes, whether it comes from Tauri IPC or an in-memory replay.
 */
import type {
	MessagePatch,
	MessageRole,
	Notice,
	RuntimeEvent,
	SlashCommand,
	SubagentEvent,
	ThinkingLevel,
	ToolCallEvent,
	UsageReport,
} from "./domain";
import { THINKING_LEVELS } from "./domain";
import { parseUiRequest } from "./validate-interaction";
import {
	asArray,
	asEnum,
	asJson,
	asNullableString,
	asNumber,
	asObject,
	asString,
	asStringArray,
	fail,
	required,
} from "./validate-primitives";
import { parseSessionRef } from "./validate-runtime";

const MESSAGE_ROLES = ["user", "assistant", "system"] as const;
const TOOL_PHASES = ["started", "updated", "requires-action", "finished"] as const;
const TURN_STATUSES = ["completed", "aborted", "failed"] as const;
const STOP_REASONS = ["shutdown", "crashed", "restarted"] as const;
const NOTICE_LEVELS = ["info", "warning", "error"] as const;
const SUBAGENT_PHASES = ["started", "updated", "finished"] as const;
const MESSAGE_STATUSES = ["streaming", "complete", "error"] as const;
const EVENT_TYPES = [
	"bound",
	"commands-available",
	"model-changed",
	"turn-started",
	"message-updated",
	"tool-call",
	"ui-requested",
	"turn-yielded",
	"session-settled",
	"subagent",
	"notice",
	"stopped",
	"unknown",
] as const;

function parseThinkingLevel(value: unknown, path: string): ThinkingLevel | null {
	return value === null ? null : asEnum(value, path, THINKING_LEVELS);
}

function parseThinkingLevels(value: unknown, path: string): ThinkingLevel[] {
	return asArray(value, path).map((level, index) =>
		asEnum(level, `${path}[${index}]`, THINKING_LEVELS),
	);
}

function parseToolCallEvent(value: unknown, path: string): ToolCallEvent {
	const object = asObject(value, path);
	const event: ToolCallEvent = {
		callId: asString(required(object, "callId", path), `${path}.callId`),
		phase: asEnum<typeof TOOL_PHASES>(
			required(object, "phase", path),
			`${path}.phase`,
			TOOL_PHASES,
		),
		tool: asString(required(object, "tool", path), `${path}.tool`),
	};
	if ("input" in object) event.input = asJson(object.input, `${path}.input`);
	if ("output" in object) event.output = asString(object.output, `${path}.output`);
	if ("exitCode" in object) {
		event.exitCode =
			object.exitCode === null ? null : asNumber(object.exitCode, `${path}.exitCode`);
	}
	if ("error" in object) {
		event.error = asNullableString(object.error, `${path}.error`);
	}
	return event;
}

function parseSubagentEvent(value: unknown, path: string): SubagentEvent {
	const object = asObject(value, path);
	return {
		subagentId: asString(required(object, "subagentId", path), `${path}.subagentId`),
		phase: asEnum<typeof SUBAGENT_PHASES>(
			required(object, "phase", path),
			`${path}.phase`,
			SUBAGENT_PHASES,
		),
		title: asNullableString(required(object, "title", path), `${path}.title`),
		status: asNullableString(required(object, "status", path), `${path}.status`),
	};
}

function asCount(value: unknown, path: string): number {
	const n = asNumber(value, path);
	if (!Number.isInteger(n) || n < 0) fail(path, "expected a non-negative integer");
	return n;
}

function asCost(value: unknown, path: string): number {
	const n = asNumber(value, path);
	if (n < 0) fail(path, "expected a non-negative number");
	return n;
}

export function parseUsageReport(value: unknown, path: string): UsageReport {
	const object = asObject(value, path);
	const cost = asObject(required(object, "cost", path), `${path}.cost`);
	return {
		inputTokens: asCount(required(object, "inputTokens", path), `${path}.inputTokens`),
		outputTokens: asCount(required(object, "outputTokens", path), `${path}.outputTokens`),
		cacheReadTokens: asCount(required(object, "cacheReadTokens", path), `${path}.cacheReadTokens`),
		cacheWriteTokens: asCount(
			required(object, "cacheWriteTokens", path),
			`${path}.cacheWriteTokens`,
		),
		totalTokens: asCount(required(object, "totalTokens", path), `${path}.totalTokens`),
		cost: {
			input: asCost(required(cost, "input", `${path}.cost`), `${path}.cost.input`),
			output: asCost(required(cost, "output", `${path}.cost`), `${path}.cost.output`),
			cacheRead: asCost(required(cost, "cacheRead", `${path}.cost`), `${path}.cost.cacheRead`),
			cacheWrite: asCost(required(cost, "cacheWrite", `${path}.cost`), `${path}.cost.cacheWrite`),
			total: asCost(required(cost, "total", `${path}.cost`), `${path}.cost.total`),
		},
	};
}

function parseMessagePatch(value: unknown, path: string): MessagePatch {
	const object = asObject(value, path);
	const patch: MessagePatch = {};
	if ("appendText" in object) {
		patch.appendText = asString(object.appendText, `${path}.appendText`);
	}
	if ("replaceText" in object) {
		patch.replaceText = asString(object.replaceText, `${path}.replaceText`);
	}
	if ("appendReasoning" in object) {
		patch.appendReasoning = asString(object.appendReasoning, `${path}.appendReasoning`);
	}
	if ("status" in object) {
		patch.status = asEnum(object.status, `${path}.status`, MESSAGE_STATUSES);
	}
	return patch;
}

function parseNotice(value: unknown, path: string): Notice {
	const notice = asObject(value, path);
	return {
		level: asEnum(required(notice, "level", path), `${path}.level`, NOTICE_LEVELS),
		message: asString(required(notice, "message", path), `${path}.message`),
		// Rust omits `code` entirely when there is none; absent means null.
		code: notice.code === undefined ? null : asNullableString(notice.code, `${path}.code`),
	};
}

export function parseRuntimeEvent(value: unknown, path = "event"): RuntimeEvent {
	const object = asObject(value, path);
	const type = asEnum(required(object, "type", path), `${path}.type`, EVENT_TYPES);

	switch (type) {
		case "bound":
			return {
				type,
				session: parseSessionRef(required(object, "session", path), `${path}.session`),
			};
		case "model-changed":
			return {
				type,
				provider: asString(required(object, "provider", path), `${path}.provider`),
				modelId: asString(required(object, "modelId", path), `${path}.modelId`),
				modelName: asString(required(object, "modelName", path), `${path}.modelName`),
				thinkingLevel: parseThinkingLevel(
					required(object, "thinkingLevel", path),
					`${path}.thinkingLevel`,
				),
				thinkingLevels: parseThinkingLevels(
					required(object, "thinkingLevels", path),
					`${path}.thinkingLevels`,
				),
			};
		case "commands-available":
			return {
				type,
				commands: asArray(required(object, "commands", path), `${path}.commands`).map(
					(command, index) => parseSlashCommand(command, `${path}.commands[${index}]`),
				),
			};
		case "turn-started":
			return {
				type,
				turnId: asString(required(object, "turnId", path), `${path}.turnId`),
			};
		case "message-updated":
			return {
				type,
				messageId: asString(required(object, "messageId", path), `${path}.messageId`),
				role: asEnum<typeof MESSAGE_ROLES>(
					required(object, "role", path),
					`${path}.role`,
					MESSAGE_ROLES,
				) as MessageRole,
				patch: parseMessagePatch(required(object, "patch", path), `${path}.patch`),
			};
		case "tool-call":
			return {
				type,
				event: parseToolCallEvent(required(object, "event", path), `${path}.event`),
			};
		case "ui-requested":
			return {
				type,
				request: parseUiRequest(required(object, "request", path), `${path}.request`),
			};
		case "turn-yielded":
			return {
				type,
				turnId: asString(required(object, "turnId", path), `${path}.turnId`),
				status: asEnum<typeof TURN_STATUSES>(
					required(object, "status", path),
					`${path}.status`,
					TURN_STATUSES,
				),
				usage:
					object.usage === null || object.usage === undefined
						? null
						: parseUsageReport(object.usage, `${path}.usage`),
			};
		case "session-settled":
			return { type };
		case "subagent":
			return {
				type,
				event: parseSubagentEvent(required(object, "event", path), `${path}.event`),
			};
		case "notice":
			return { type, notice: parseNotice(required(object, "notice", path), `${path}.notice`) };
		case "stopped":
			return {
				type,
				reason: asEnum<typeof STOP_REASONS>(
					required(object, "reason", path),
					`${path}.reason`,
					STOP_REASONS,
				),
			};
		case "unknown":
			return {
				type,
				wireType: asString(required(object, "wireType", path), `${path}.wireType`),
				payload: asJson(required(object, "payload", path), `${path}.payload`),
			};
	}
}

/** One slash command from the runtime's catalog. */
function parseSlashCommand(value: unknown, path: string): SlashCommand {
	const object = asObject(value, path);
	const aliases = object.aliases;
	return {
		name: asString(required(object, "name", path), `${path}.name`),
		description: asNullableString(required(object, "description", path), `${path}.description`),
		argumentHint: asNullableString(required(object, "argumentHint", path), `${path}.argumentHint`),
		aliases: aliases === undefined ? [] : asStringArray(aliases, `${path}.aliases`),
		source: asString(required(object, "source", path), `${path}.source`),
	};
}
