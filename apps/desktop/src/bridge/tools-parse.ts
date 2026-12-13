import { isJsonValue, type JsonValue } from "@minds/runtime-contract";
import { asBooleanField, asRecord, asStringArrayField, asStringField } from "./parse";

export function object(value: unknown, path: string) {
	if (Array.isArray(value)) throw new Error(`${path} 应为对象`);
	return asRecord(value, path);
}

export function json(value: unknown, path: string): JsonValue {
	if (!isJsonValue(value)) throw new Error(`${path} 应为 JSON 值`);
	return value;
}

export function text(value: unknown, path: string) {
	if (typeof value !== "string") throw new Error(`${path} 应为字符串`);
	return value;
}

export function nonempty(value: unknown, path: string) {
	const result = text(value, path);
	if (!result.trim()) throw new Error(`${path} 不能为空`);
	return result;
}

export function optionalText(value: unknown, path: string) {
	return value === undefined ? undefined : text(value, path);
}

export function timestamp(value: unknown, path: string) {
	const result = text(value, path);
	if (!Number.isFinite(Date.parse(result))) throw new Error(`${path} 时间无效`);
	return result;
}

export function count(value: unknown, path: string) {
	if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 0) {
		throw new Error(`${path} 应为非负安全整数`);
	}
	return value;
}

export function oneOf<const T extends string>(
	value: unknown,
	path: string,
	choices: readonly T[],
): T {
	const result = choices.find((option) => value === option);
	if (result === undefined) throw new Error(`${path} 枚举值无效`);
	return result;
}

export function list<T>(
	value: unknown,
	path: string,
	parse: (item: unknown, at: string) => T,
): T[] {
	if (!Array.isArray(value)) throw new Error(`${path} 应为数组`);
	return value.map((item: unknown, index) => parse(item, `${path}[${index}]`));
}

function category(value: unknown, path: string) {
	return oneOf(value, path, [
		"desktop",
		"developer",
		"file-media",
		"system",
		"browser",
		"audio-video",
		"embedded",
		"web",
		"notebook",
	]);
}

function executor(value: unknown, path: string) {
	const record = object(value, path);
	const type = oneOf(record.type, `${path}.type`, [
		"native",
		"system",
		"script",
		"mcp",
		"host-tool",
	]);
	switch (type) {
		case "native":
			return { type, function: nonempty(record.function, `${path}.function`) };
		case "system":
			return { type, api: nonempty(record.api, `${path}.api`) };
		case "script":
			return {
				type,
				runtime: oneOf(record.runtime, `${path}.runtime`, ["power-shell", "python", "node-js"]),
				entry: nonempty(record.entry, `${path}.entry`),
			};
		case "mcp":
			return {
				type,
				server: nonempty(record.server, `${path}.server`),
				tool: nonempty(record.tool, `${path}.tool`),
			};
		case "host-tool":
			return { type };
	}
}

function annotations(value: unknown, path: string) {
	const record = object(value, path);
	return {
		readOnlyHint: asBooleanField(record, "readOnlyHint", path),
		destructiveHint: asBooleanField(record, "destructiveHint", path),
		openWorldHint: asBooleanField(record, "openWorldHint", path),
		idempotentHint: asBooleanField(record, "idempotentHint", path),
		requiresScreenCapture: asBooleanField(record, "requiresScreenCapture", path),
		requiresInputControl: asBooleanField(record, "requiresInputControl", path),
		requiresAdmin: asBooleanField(record, "requiresAdmin", path),
	};
}

function policy(value: unknown, path: string) {
	const record = object(value, path);
	return {
		timeoutMs: count(record.timeoutMs, `${path}.timeoutMs`),
		cancellable: asBooleanField(record, "cancellable", path),
		maxOutputBytes: count(record.maxOutputBytes, `${path}.maxOutputBytes`),
	};
}

function schema(value: unknown, path: string) {
	if (typeof value === "boolean") return value;
	return json(object(value, path), path);
}

function node(value: unknown, path: string) {
	const record = object(value, path);
	return {
		id: nonempty(record.id, `${path}.id`),
		name: asStringField(record, "name", path),
		category: category(record.category, `${path}.category`),
	};
}

export function parseManifest(value: unknown, path: string) {
	const record = object(value, path);
	return {
		...node(record, path),
		description: asStringField(record, "description", path),
		version: asStringField(record, "version", path),
		packId: optionalText(record.packId, `${path}.packId`),
		inputSchema: schema(record.inputSchema, `${path}.inputSchema`),
		outputSchema:
			record.outputSchema === undefined
				? undefined
				: schema(record.outputSchema, `${path}.outputSchema`),
		executor: executor(record.executor, `${path}.executor`),
		// serde kebab-case splits each capital in MacOS.
		platform: list(record.platform, `${path}.platform`, (item, at) =>
			oneOf(item, at, ["windows", "linux", "mac-o-s"]),
		),
		dependencies: asStringArrayField(record, "dependencies", path),
		annotations: annotations(record.annotations, `${path}.annotations`),
		execution: policy(record.execution, `${path}.execution`),
	};
}

export function parseExecution(value: unknown, path: string) {
	const record = object(value, path);
	const id = asStringField(record, "id", path);
	if (!/^[1-9]\d{0,18}$/.test(id) || BigInt(id) > 9223372036854775807n) {
		throw new Error(`${path}.id 应为十进制记录 ID`);
	}
	return {
		id,
		timestamp: timestamp(record.timestamp, `${path}.timestamp`),
		sessionId: asStringField(record, "sessionId", path),
		toolId: nonempty(record.toolId, `${path}.toolId`),
		argsHash: asStringField(record, "argsHash", path),
		status: oneOf(record.status, `${path}.status`, [
			"success",
			"error",
			"cancelled",
			"timed-out",
			"denied",
		]),
		durationMs: count(record.durationMs, `${path}.durationMs`),
		errorCode: record.errorCode === null ? null : asStringField(record, "errorCode", path),
	};
}

export function decision(value: unknown, path: string) {
	return oneOf(value, path, ["allow", "deny", "ask"]);
}

export function parsePermission(value: unknown, path: string) {
	const record = object(value, path);
	return {
		toolId: nonempty(record.toolId, `${path}.toolId`),
		decision: decision(record.decision, `${path}.decision`),
		reason: record.reason === null ? null : asStringField(record, "reason", path),
	};
}

export function parseRecipe(value: unknown, path: string) {
	const record = object(value, path);
	return {
		id: nonempty(record.id, `${path}.id`),
		name: asStringField(record, "name", path),
		description: asStringField(record, "description", path),
		version: asStringField(record, "version", path),
		stepCount: count(record.stepCount, `${path}.stepCount`),
	};
}

export function parseGraph(value: unknown) {
	const graph = object(value, "graph");
	return {
		nodes: list(graph.nodes, "graph.nodes", node),
		edges: list(graph.edges, "graph.edges", (item, path) => {
			const record = object(item, path);
			return { from: nonempty(record.from, `${path}.from`), to: nonempty(record.to, `${path}.to`) };
		}),
	};
}

export type ToolManifest = ReturnType<typeof parseManifest>;
export type ToolCategory = ToolManifest["category"];
export type Platform = ToolManifest["platform"][number];
export type ExecutorRef = ToolManifest["executor"];
export type ToolAnnotations = ToolManifest["annotations"];
export type ExecutionPolicy = ToolManifest["execution"];
export type ToolExecution = ReturnType<typeof parseExecution>;
export type ToolPermission = ReturnType<typeof parsePermission>;
export type RecipeSummary = ReturnType<typeof parseRecipe>;
export type DependencyGraph = ReturnType<typeof parseGraph>;
