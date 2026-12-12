/**
 * Parsers for runtime identity and session references. These arrive from IPC
 * and script fixtures, so every field is checked instead of cast.
 */
import type {
	Capabilities,
	RuntimeDescriptor,
	RuntimeKind,
	RuntimeSource,
	SessionRef,
} from "./domain";
import {
	asArray,
	asBoolean,
	asEnum,
	asNullableString,
	asObject,
	asString,
	required,
} from "./validate-primitives";

const RUNTIME_KINDS = ["omp", "custom", "third-party"] as const;
const RUNTIME_SOURCES = ["system", "managed", "bundled", "synthetic"] as const;

export function parseCapabilities(value: unknown, path = "capabilities"): Capabilities {
	const object = asObject(value, path);
	return {
		streaming: asBoolean(required(object, "streaming", path), `${path}.streaming`),
		toolCalls: asBoolean(required(object, "toolCalls", path), `${path}.toolCalls`),
		interrupt: asBoolean(required(object, "interrupt", path), `${path}.interrupt`),
		uiRequests: asBoolean(required(object, "uiRequests", path), `${path}.uiRequests`),
		approvals: asBoolean(required(object, "approvals", path), `${path}.approvals`),
		sessionList: asBoolean(required(object, "sessionList", path), `${path}.sessionList`),
		subagents: asBoolean(required(object, "subagents", path), `${path}.subagents`),
		modelSwitch: asBoolean(required(object, "modelSwitch", path), `${path}.modelSwitch`),
	};
}

export function parseRuntimeDescriptor(value: unknown, path = "runtime"): RuntimeDescriptor {
	const object = asObject(value, path);
	return {
		id: asString(required(object, "id", path), `${path}.id`),
		kind: asEnum<typeof RUNTIME_KINDS>(
			required(object, "kind", path),
			`${path}.kind`,
			RUNTIME_KINDS,
		) as RuntimeKind,
		displayName: asString(required(object, "displayName", path), `${path}.displayName`),
		version: asNullableString(required(object, "version", path), `${path}.version`),
		source: asEnum<typeof RUNTIME_SOURCES>(
			required(object, "source", path),
			`${path}.source`,
			RUNTIME_SOURCES,
		) as RuntimeSource,
		capabilities: parseCapabilities(required(object, "capabilities", path), `${path}.capabilities`),
	};
}

export function parseRuntimeDescriptorList(value: unknown, path = "runtimes"): RuntimeDescriptor[] {
	return asArray(value, path).map((item, index) =>
		parseRuntimeDescriptor(item, `${path}[${index}]`),
	);
}

export function parseSessionRef(value: unknown, path = "session"): SessionRef {
	const object = asObject(value, path);
	return {
		sessionId: asString(required(object, "sessionId", path), `${path}.sessionId`),
		cwd: asNullableString(required(object, "cwd", path), `${path}.cwd`),
		title: asNullableString(required(object, "title", path), `${path}.title`),
		// Optional in the domain type; preserve it when the runtime sends it
		// instead of silently dropping workspace scoping.
		workspaceId:
			object.workspaceId === undefined
				? undefined
				: asString(object.workspaceId, `${path}.workspaceId`),
	};
}
