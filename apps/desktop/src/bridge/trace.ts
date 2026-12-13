import { invoke } from "@tauri-apps/api/core";
import { isTauriHost } from "./host";
import {
	asArrayField,
	asBooleanField,
	asNullableStringField,
	asNumberField,
	asRecord,
	asStringArrayField,
	asStringField,
} from "./parse";

type Fields = Record<string, unknown>;

function record(value: unknown, path: string): Fields {
	if (Array.isArray(value)) throw new Error(`${path}: expected an object`);
	return asRecord(value, path);
}

function member<const T extends string>(value: unknown, options: readonly T[], path: string): T {
	const match = options.find((option) => option === value);
	if (match === undefined) throw new Error(`${path}: unknown value`);
	return match;
}

function count(value: unknown, path: string): number {
	if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 0) {
		throw new Error(`${path}: expected a non-negative safe integer`);
	}
	return value;
}

function identifier(item: Fields, key: string, path: string) {
	const id = asStringField(item, key, path);
	if (!id.trim()) throw new Error(`${path}.${key}: empty identifier`);
	return id;
}

function times(item: Fields, path: string) {
	const startedAt = count(item.startedAt, `${path}.startedAt`);
	const finishedAt = item.finishedAt == null ? null : count(item.finishedAt, `${path}.finishedAt`);
	return { startedAt, finishedAt };
}

function traceFields(item: Fields, path: string) {
	return {
		id: identifier(item, "id", path),
		sessionId: asNullableStringField(item, "sessionId", path),
		title: asNullableStringField(item, "title", path),
		status: member(item.status, ["running", "completed", "failed", "cancelled"], `${path}.status`),
		...times(item, path),
	};
}

export function parseTraceList(value: unknown) {
	if (!Array.isArray(value)) throw new Error("traces: expected an array");
	const ids = new Set<string>();
	return value.map((entry: unknown, index) => {
		const path = `traces[${index}]`;
		const item = record(entry, path);
		const trace = traceFields(item, path);
		if (ids.has(trace.id)) throw new Error(`${path}.id: duplicate id`);
		ids.add(trace.id);
		return { ...trace, spanCount: count(item.spanCount, `${path}.spanCount`) };
	});
}

export type TraceSummary = ReturnType<typeof parseTraceList>[number];

function parseKind(value: unknown, path: string) {
	const item = record(value, path);
	const text = (key: string) => asStringField(item, key, path);
	const optionalCount = (key: string) =>
		item[key] === undefined ? undefined : count(item[key], `${path}.${key}`);
	const kind = member(
		item.kind,
		[
			"agent",
			"chain",
			"generation",
			"tool",
			"approval",
			"retriever",
			"embedding",
			"guardrail",
			"evaluator",
			"event",
		],
		`${path}.kind`,
	);
	switch (kind) {
		case "generation":
			return {
				kind,
				provider: text("provider"),
				modelName: text("modelName"),
				inputTokens: optionalCount("inputTokens"),
				outputTokens: optionalCount("outputTokens"),
				cacheReadTokens: optionalCount("cacheReadTokens"),
				cacheWriteTokens: optionalCount("cacheWriteTokens"),
				cost: item.cost === undefined ? undefined : asNumberField(item, "cost", path),
				finishReason: asNullableStringField(item, "finishReason", path) ?? undefined,
			};
		case "tool": {
			const exitCode = item.exitCode;
			if (
				exitCode !== undefined &&
				(typeof exitCode !== "number" ||
					!Number.isInteger(exitCode) ||
					exitCode < -2147483648 ||
					exitCode > 2147483647)
			) {
				throw new Error(`${path}.exitCode: invalid integer`);
			}
			return {
				kind,
				toolName: text("toolName"),
				exitCode,
				isError: asBooleanField(item, "isError", path),
			};
		}
		case "approval":
			return {
				kind,
				toolName: text("toolName"),
				approved: asBooleanField(item, "approved", path),
				waitDurationUs: count(item.waitDurationUs, `${path}.waitDurationUs`),
			};
		case "retriever":
			return {
				kind,
				query: asNullableStringField(item, "query", path) ?? undefined,
				resultCount: count(item.resultCount, `${path}.resultCount`),
			};
		case "embedding":
			return {
				kind,
				provider: text("provider"),
				modelName: text("modelName"),
				tokenCount: count(item.tokenCount, `${path}.tokenCount`),
			};
		case "evaluator":
			return {
				kind,
				evaluatorKind: text("evaluatorKind"),
				score: item.score === undefined ? undefined : asNumberField(item, "score", path),
			};
		default:
			return { kind };
	}
}

export type SpanKind = ReturnType<typeof parseKind>;

function parseContent(value: unknown, path: string) {
	if (value == null) return null;
	const item = record(value, path);
	if (!Object.hasOwn(item, "value")) throw new Error(`${path}.value: missing payload`);
	return { source: member(item.source, ["inline", "ref"], `${path}.source`), value: item.value };
}

export type SpanContent = NonNullable<ReturnType<typeof parseContent>>;

function parseEvent(value: unknown, path: string) {
	const item = record(value, path);
	const name = asStringField(item, "name", path);
	const attributes =
		item.attributes === undefined ? undefined : record(item.attributes, `${path}.attributes`);
	if (name === "turn-usage") {
		if (!attributes) throw new Error(`${path}.attributes: missing usage`);
		counters(attributes, `${path}.attributes`);
	}
	return {
		name,
		timestamp: count(item.timestamp, `${path}.timestamp`),
		attributes,
	};
}

export type SpanEvent = ReturnType<typeof parseEvent>;

const categories = [
	"invalid-arguments",
	"tool-not-found",
	"permission-denied",
	"timeout",
	"cancelled",
	"execution-failure",
	"dependency-unavailable",
	"provider-failure",
	"environment-missing",
	"unknown",
] as const;
const recovery = [
	"none",
	"retry",
	"corrected-arguments",
	"repaired-environment",
	"approved-after-denial",
	"escalated-to-user",
] as const;

export type ErrorCategory = (typeof categories)[number];
export type RecoveryAction = (typeof recovery)[number];

function parseError(value: unknown, path: string) {
	if (value == null) return null;
	const item = record(value, path);
	return {
		kind: asStringField(item, "kind", path),
		message: asStringField(item, "message", path),
		category:
			item.category == null ? undefined : member(item.category, categories, `${path}.category`),
		recoveryAction:
			item.recoveryAction == null
				? undefined
				: member(item.recoveryAction, recovery, `${path}.recoveryAction`),
	};
}

export type SpanError = NonNullable<ReturnType<typeof parseError>>;

function parseSpan(value: unknown, path: string, traceId: string) {
	const item = record(value, path);
	if (item.traceId !== traceId) throw new Error(`${path}.traceId: wrong trace`);
	const events = item.events === undefined ? [] : asArrayField(item, "events", path);
	return {
		id: identifier(item, "id", path),
		traceId,
		parentId: asNullableStringField(item, "parentId", path),
		name: asStringField(item, "name", path),
		kind: parseKind(item.kind, `${path}.kind`),
		status: member(item.status, ["unset", "ok", "error"], `${path}.status`),
		...times(item, path),
		input: parseContent(item.input, `${path}.input`),
		output: parseContent(item.output, `${path}.output`),
		events: events.map((event, i) => parseEvent(event, `${path}.events[${i}]`)),
		error: parseError(item.error, `${path}.error`),
		errorCategory:
			item.errorCategory == null
				? null
				: member(item.errorCategory, categories, `${path}.errorCategory`),
		recoveryAction:
			item.recoveryAction == null
				? null
				: member(item.recoveryAction, recovery, `${path}.recoveryAction`),
	};
}

export type SpanData = ReturnType<typeof parseSpan>;

function counters(item: Fields, path: string) {
	const read = (key: string) => (item[key] === null ? null : count(item[key], `${path}.${key}`));
	return {
		inputTokens: read("inputTokens"),
		outputTokens: read("outputTokens"),
		cacheReadTokens: read("cacheReadTokens"),
		cacheWriteTokens: read("cacheWriteTokens"),
		totalTokens: read("totalTokens"),
	};
}

export type TurnUsage = ReturnType<typeof counters>;

export function parseTraceDetail(value: unknown, expectedId?: string) {
	const item = record(value, "detail");
	const row = record(item.trace, "trace");
	const trace = { ...traceFields(row, "trace"), tags: asStringArrayField(row, "tags", "trace") };
	if (expectedId !== undefined && trace.id !== expectedId) throw new Error("trace.id: wrong trace");
	const spans = asArrayField(item, "spans", "detail").map((span, i) =>
		parseSpan(span, `spans[${i}]`, trace.id),
	);
	if (new Set(spans.map((span) => span.id)).size !== spans.length)
		throw new Error("spans: duplicate id");
	const usage = item.usage == null ? null : counters(record(item.usage, "usage"), "usage");
	return { trace, spans, usage };
}

export type TraceDetail = ReturnType<typeof parseTraceDetail>;

function parseTool(value: unknown, index: number) {
	const path = `tools[${index}]`;
	const item = record(value, path);
	const calls = count(item.calls, `${path}.calls`);
	const errors = count(item.errors, `${path}.errors`);
	if (errors > calls) throw new Error(`${path}: errors exceed calls`);
	return { toolName: asStringField(item, "toolName", path), calls, errors };
}

export type ToolReliability = ReturnType<typeof parseTool>;

export function parseReliabilitySummary(value: unknown) {
	const item = record(value, "reliability");
	const read = (key: string) => count(item[key], `reliability.${key}`);
	const tracesTotal = read("tracesTotal");
	const tracesCompleted = read("tracesCompleted");
	const tracesFailed = read("tracesFailed");
	const tracesCancelled = read("tracesCancelled");
	const tracesWithUsage = read("tracesWithUsage");
	const spansTotal = read("spansTotal");
	const spansError = read("spansError");
	const usage = counters(item, "reliability");
	if (
		tracesCompleted + tracesFailed + tracesCancelled > tracesTotal ||
		tracesWithUsage > tracesTotal ||
		spansError > spansTotal ||
		(tracesWithUsage === 0 && Object.values(usage).some((n) => n !== null))
	) {
		throw new Error("reliability: inconsistent totals");
	}
	const byCategory = asArrayField(item, "byCategory", "reliability").map(
		(pair, i): [string, number] => {
			if (
				!Array.isArray(pair) ||
				pair.length !== 2 ||
				typeof pair[0] !== "string" ||
				!/^[A-J]$/.test(pair[0])
			) {
				throw new Error(`byCategory[${i}]: invalid category`);
			}
			return [pair[0], count(pair[1], `byCategory[${i}][1]`)];
		},
	);
	const tools = asArrayField(item, "tools", "reliability").map(parseTool);
	if (
		new Set(byCategory.map(([code]) => code)).size !== byCategory.length ||
		byCategory.reduce((sum, [, n]) => sum + n, 0) !== spansError ||
		tools.reduce((sum, tool) => sum + tool.calls, 0) > spansTotal ||
		tools.reduce((sum, tool) => sum + tool.errors, 0) > spansError
	) {
		throw new Error("reliability: inconsistent breakdown");
	}
	return {
		tracesTotal,
		tracesCompleted,
		tracesFailed,
		tracesCancelled,
		tracesWithUsage,
		spansTotal,
		spansError,
		byCategory,
		tools,
		...usage,
	};
}

export type ReliabilitySummary = ReturnType<typeof parseReliabilitySummary>;

export async function listTraces(options?: {
	sessionId?: string;
	limit?: number;
}): Promise<TraceSummary[]> {
	if (!isTauriHost) return [];
	return parseTraceList(
		await invoke<unknown>("list_traces", {
			sessionId: options?.sessionId ?? null,
			limit: options?.limit ?? null,
		}),
	);
}

export async function loadTrace(traceId: string): Promise<TraceDetail> {
	return parseTraceDetail(await invoke<unknown>("load_trace", { traceId }), traceId);
}

export async function traceReliability(): Promise<ReliabilitySummary> {
	if (!isTauriHost) {
		return {
			tracesTotal: 0,
			tracesCompleted: 0,
			tracesFailed: 0,
			tracesCancelled: 0,
			tracesWithUsage: 0,
			spansTotal: 0,
			spansError: 0,
			byCategory: [],
			tools: [],
			inputTokens: null,
			outputTokens: null,
			cacheReadTokens: null,
			cacheWriteTokens: null,
			totalTokens: null,
		};
	}
	return parseReliabilitySummary(await invoke<unknown>("trace_reliability"));
}
