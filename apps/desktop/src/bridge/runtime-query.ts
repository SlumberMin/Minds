//! Runtime queries: round-trip questions the open runtime itself answers.
//!
//! Unlike the session bridge (offline reads and fire-and-forget commands),
//! these go through the runtime process and block on its answer. They live
//! apart because their payload types come from the domain query contract.

import { invoke } from "@tauri-apps/api/core";

function toError(error: unknown): Error {
	if (typeof error === "object" && error !== null) {
		const shape = error as { message?: unknown };
		if (typeof shape.message === "string") return new Error(shape.message);
	}
	return new Error(String(error));
}

/** Runtime-reported context-window pressure; absent when the runtime cannot know. */
export interface ContextUsageDto {
	tokens: number;
	contextWindow: number;
	percent: number;
}

/** Mirror of `SessionStats` in crates/runtime/src/domain.rs. */
export interface SessionStatsDto {
	sessionId: string;
	userMessages: number;
	assistantMessages: number;
	toolCalls: number;
	toolResults: number;
	totalMessages: number;
	inputTokens: number;
	outputTokens: number;
	cacheReadTokens: number;
	cacheWriteTokens: number;
	totalTokens: number;
	reasoningTokens: number;
	premiumRequests: number;
	cost: number;
	context: ContextUsageDto | null;
}

/** Parse the runtime's stats payload; throws with a field path on any mismatch. */
export function parseSessionStats(value: unknown): SessionStatsDto {
	if (typeof value !== "object" || value === null) {
		throw new Error("session stats: expected an object");
	}
	const record = value as Record<string, unknown>;
	const count = (key: string): number => {
		const field = record[key];
		if (typeof field !== "number" || !Number.isFinite(field)) {
			throw new Error(`session stats.${key}: expected a number`);
		}
		return field;
	};
	if (typeof record.sessionId !== "string") {
		throw new Error("session stats.sessionId: expected a string");
	}
	let context: ContextUsageDto | null = null;
	if (record.context !== null && record.context !== undefined) {
		if (typeof record.context !== "object") throw new Error("session stats.context");
		const usage = record.context as Record<string, unknown>;
		for (const key of ["tokens", "contextWindow", "percent"] as const) {
			if (typeof usage[key] !== "number") throw new Error(`session stats.context.${key}`);
		}
		context = {
			tokens: usage.tokens as number,
			contextWindow: usage.contextWindow as number,
			percent: usage.percent as number,
		};
	}
	return {
		sessionId: record.sessionId,
		userMessages: count("userMessages"),
		assistantMessages: count("assistantMessages"),
		toolCalls: count("toolCalls"),
		toolResults: count("toolResults"),
		totalMessages: count("totalMessages"),
		inputTokens: count("inputTokens"),
		outputTokens: count("outputTokens"),
		cacheReadTokens: count("cacheReadTokens"),
		cacheWriteTokens: count("cacheWriteTokens"),
		totalTokens: count("totalTokens"),
		reasoningTokens: count("reasoningTokens"),
		premiumRequests: count("premiumRequests"),
		cost: count("cost"),
		context,
	};
}

/**
 * Ask the runtime for its authoritative session totals.
 *
 * The turn-by-turn accumulation in the renderer only sees what the runtime
 * reported mid-flight; this is the number the session file itself backs.
 */
export async function sessionStats(sessionId: string): Promise<SessionStatsDto> {
	try {
		return parseSessionStats(await invoke<unknown>("session_stats", { sessionId }));
	} catch (error) {
		throw toError(error);
	}
}

/** Which sessions a running runtime process owns; `unknown` counts as free. */
export interface SessionLeaseDto {
	held: string[];
	unknown: string[];
}

/**
 * Probe session ownership through an open session's process. Fails closed:
 * anything that does not parse is an error, never "free".
 */
export async function checkSessionLease(
	sessionId: string,
	targets: string[],
): Promise<SessionLeaseDto> {
	try {
		const raw = await invoke<unknown>("check_session_lease", { sessionId, targets });
		if (typeof raw !== "object" || raw === null) {
			throw new Error("lease: expected an object");
		}
		const record = raw as Record<string, unknown>;
		const strings = (key: string): string[] => {
			const field = record[key];
			if (!Array.isArray(field) || field.some((item) => typeof item !== "string")) {
				throw new Error(`lease.${key}: expected string[]`);
			}
			return field as string[];
		};
		return { held: strings("held"), unknown: strings("unknown") };
	} catch (error) {
		throw toError(error);
	}
}

/** A provider that can sign in through the browser instead of an API key. */
export interface LoginProviderDto {
	id: string;
	name: string;
	available: boolean;
	authenticated: boolean;
}

/** OAuth-capable providers and their login state, from the runtime itself. */
export async function loginProviders(sessionId: string): Promise<LoginProviderDto[]> {
	try {
		const raw = await invoke<unknown>("login_providers", { sessionId });
		if (!Array.isArray(raw)) throw new Error("login providers: expected an array");
		return raw.map((entry, index) => {
			const record = entry as Record<string, unknown>;
			const text = (key: string): string => {
				const field = record[key];
				if (typeof field !== "string") throw new Error(`providers[${index}].${key}`);
				return field;
			};
			const flag = (key: string): boolean => {
				if (typeof record[key] !== "boolean") throw new Error(`providers[${index}].${key}`);
				return record[key] as boolean;
			};
			return {
				id: text("id"),
				name: text("name"),
				available: flag("available"),
				authenticated: flag("authenticated"),
			};
		});
	} catch (error) {
		throw toError(error);
	}
}
