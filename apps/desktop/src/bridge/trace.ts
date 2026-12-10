import { invoke } from "@tauri-apps/api/core";
import { isTauriHost } from "./host";

export interface TraceSummary {
	id: string;
	sessionId: string | null;
	title: string | null;
	status: string;
	startedAt: number;
	finishedAt: number | null;
	spanCount: number;
}

export interface SpanData {
	id: string;
	traceId: string;
	parentId: string | null;
	kind: SpanKind;
	name: string;
	status: string;
	startedAt: number;
	finishedAt: number | null;
	input: SpanContent | null;
	output: SpanContent | null;
	events: SpanEvent[];
	error: SpanError | null;
}

export type SpanKind =
	| { kind: "agent" }
	| { kind: "chain" }
	| {
			kind: "generation";
			provider: string;
			modelName: string;
			inputTokens?: number;
			outputTokens?: number;
			cost?: number;
	  }
	| { kind: "tool"; toolName: string; exitCode?: number; isError: boolean }
	| { kind: "approval"; toolName: string; approved: boolean; waitDurationUs: number }
	| { kind: "retriever"; query?: string; resultCount: number }
	| { kind: "embedding"; provider: string; modelName: string; tokenCount: number }
	| { kind: "guardrail" }
	| { kind: "evaluator"; kind_: string; score?: number }
	| { kind: "event" };

export interface SpanContent {
	source: "inline" | "ref";
	value: unknown;
}

export interface SpanEvent {
	name: string;
	timestamp: number;
	attributes?: Record<string, unknown>;
}

export interface SpanError {
	kind: string;
	message: string;
}

export interface TraceDetail {
	trace: {
		id: string;
		sessionId: string | null;
		title: string | null;
		tags: string[];
		startedAt: number;
		finishedAt: number | null;
		status: string;
	};
	spans: SpanData[];
}

/** List recent traces, newest first. */
export async function listTraces(options?: {
	sessionId?: string;
	limit?: number;
}): Promise<TraceSummary[]> {
	if (!isTauriHost) return [];
	return invoke<TraceSummary[]>("list_traces", {
		sessionId: options?.sessionId ?? null,
		limit: options?.limit ?? null,
	});
}

/** Load a trace with all its spans. */
export async function loadTrace(traceId: string): Promise<TraceDetail> {
	return invoke<TraceDetail>("load_trace", { traceId });
}
