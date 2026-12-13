import { describe, expect, it } from "vitest";
import { parseReliabilitySummary, parseTraceDetail, parseTraceList } from "../../../bridge/trace";
import fixture from "./trace-ipc.fixture.json";

const { list, detail, summary } = fixture;

describe("trace command DTOs", () => {
	it("accepts the SQLite replay serialized by commands::trace", () => {
		expect(parseTraceList(list)).toEqual(list);
		expect(parseReliabilitySummary(summary)).toEqual(summary);
		const parsed = parseTraceDetail(detail, "trace-1");
		expect(parsed.usage).toEqual(detail.usage);
		expect(parsed.trace.tags).toEqual([]);
		expect(parsed.spans[0]).toMatchObject({
			parentId: null,
			error: null,
			input: null,
			output: null,
		});
		expect(parsed.spans[0]?.events[0]?.attributes).toEqual(detail.usage);
	});

	it("normalizes fields omitted by serde and preserves explicit zero", () => {
		const data = parseTraceDetail({
			trace: { id: "t", status: "running", startedAt: 1 },
			spans: [
				{
					id: "s",
					traceId: "t",
					status: "unset",
					kind: { kind: "agent" },
					name: "agent",
					startedAt: 2,
				},
			],
		});
		expect(data.trace).toMatchObject({ title: null, sessionId: null, finishedAt: null, tags: [] });
		expect(data.spans[0]).toMatchObject({ events: [], finishedAt: null });
		expect(data.usage).toBeNull();
		expect(parseReliabilitySummary(summary).cacheWriteTokens).toBe(0);
	});

	it.each([
		{ status: "aborted" },
		{ id: 123 },
		{ spanCount: 2.2 },
		{ startedAt: Number.MAX_SAFE_INTEGER + 1 },
		{ finishedAt: "0" },
		{ sessionId: [] },
	])("rejects invalid summary fields %j", (patch) => {
		expect(() => parseTraceList([{ ...list[0], ...patch }])).toThrow();
	});

	it.each([
		{ status: "completed" },
		{ kind: { kind: "future" } },
		{ kind: { kind: "generation", modelName: "m", provider: "p", cacheReadTokens: -1 } },
		{ kind: { kind: "tool", toolName: "t", isError: 1 } },
		{ kind: { kind: "tool", toolName: "t", isError: false, exitCode: 1.5 } },
		{ error: { kind: "e", message: "failure", category: "Z" } },
		{ input: { source: "inline" } },
		{ output: { source: "file", value: "v" } },
		{ events: [{ name: "turn-usage", timestamp: 1, attributes: [] }] },
		{
			events: [
				{ name: "turn-usage", timestamp: 1, attributes: { ...detail.usage, inputTokens: -1 } },
			],
		},
		{ recoveryAction: "silent" },
		{ traceId: "wrong" },
		{ parentId: 2 },
	])("rejects malformed nested span fields %j", (patch) => {
		expect(() =>
			parseTraceDetail({ ...detail, spans: [{ ...detail.spans[0], ...patch }] }),
		).toThrow();
	});

	it("rejects mismatched responses or duplicate span ids", () => {
		expect(() => parseTraceList([...list, ...list])).toThrow();
		expect(() => parseTraceDetail(detail, "different")).toThrow();
		expect(() =>
			parseTraceDetail({ ...detail, spans: [...detail.spans, ...detail.spans] }),
		).toThrow();
		expect(() =>
			parseTraceDetail({ ...detail, usage: { ...detail.usage, inputTokens: Infinity } }),
		).toThrow();
	});

	it.each([
		{ tracesCompleted: 3 },
		{ tracesCancelled: -1 },
		{ tracesWithUsage: 0 },
		{ spansError: 4 },
		{ inputTokens: "0" },
		{ outputTokens: NaN },
		{ byCategory: [["A", 1, 2]] },
		{ byCategory: [["Z", 1]] },
		{ byCategory: [["A", 2]] },
		{ tools: [{ toolName: "shell", calls: 4, errors: 1 }] },
		{ tools: [{ toolName: "shell", calls: 1, errors: 2 }] },
	])("rejects malformed aggregates %j", (patch) => {
		expect(() => parseReliabilitySummary({ ...summary, ...patch })).toThrow();
	});
});
