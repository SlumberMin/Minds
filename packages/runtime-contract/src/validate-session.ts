/**
 * Parser for the state a transport reports about a session it holds. It arrives
 * over IPC, so every field is checked instead of cast.
 */
import type { SessionModel, SessionSnapshot, SessionStatus, ThinkingLevel } from "./domain";
import { THINKING_LEVELS } from "./domain";
import {
	asArray,
	asEnum,
	asNullableString,
	asNumber,
	asObject,
	asString,
	required,
} from "./validate-primitives";

const SESSION_STATUSES = ["starting", "ready", "failed", "stopped"] as const;

function parseThinkingLevel(value: unknown, path: string): ThinkingLevel | null {
	return value === null ? null : asEnum(value, path, THINKING_LEVELS);
}

function parseThinkingLevels(value: unknown, path: string): ThinkingLevel[] {
	return asArray(value, path).map((level, index) =>
		asEnum(level, `${path}[${index}]`, THINKING_LEVELS),
	);
}

function parseSessionModel(value: unknown, path: string): SessionModel {
	const object = asObject(value, path);
	return {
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
}

export function parseSessionSnapshot(value: unknown, path = "session snapshot"): SessionSnapshot {
	const object = asObject(value, path);
	const model = object.model;
	return {
		sessionId: asString(required(object, "sessionId", path), `${path}.sessionId`),
		runtimeId: asString(required(object, "runtimeId", path), `${path}.runtimeId`),
		status: asEnum<typeof SESSION_STATUSES>(
			required(object, "status", path),
			`${path}.status`,
			SESSION_STATUSES,
		) as SessionStatus,
		cursor: asNumber(required(object, "cursor", path), `${path}.cursor`),
		retainedFrom: asNumber(required(object, "retainedFrom", path), `${path}.retainedFrom`),
		cwd: asNullableString(required(object, "cwd", path), `${path}.cwd`),
		title: asNullableString(required(object, "title", path), `${path}.title`),
		model: model === null || model === undefined ? null : parseSessionModel(model, `${path}.model`),
	};
}
