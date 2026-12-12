/**
 * The expression protocol: what an agent may show, and who is allowed to ask.
 *
 * Facts come from the runtime bridge; claims come from agents, extensions and
 * users. Only facts may say "it worked", "it failed" or "I need you" — an
 * agent claiming success is not evidence of success.
 */

export const AGENT_EXPRESSIONS = [
	"greeting",
	"thinking",
	"working",
	"success",
	"celebrate",
	"attention",
	"error",
	"idle",
] as const;
export type AgentExpression = (typeof AGENT_EXPRESSIONS)[number];

export const EXPRESSION_INTENSITIES = ["subtle", "normal", "emphatic"] as const;
export type ExpressionIntensity = (typeof EXPRESSION_INTENSITIES)[number];

export type ExpressionSource = "runtime" | "system" | "user" | "extension";
export type ExpressionTrust = "fact" | "claimed";

export interface ExpressionEvent {
	id: string;
	expression: AgentExpression;
	intensity: ExpressionIntensity;
	message: string | null;
	agentId: string | null;
	sessionId: string | null;
	source: ExpressionSource;
	trust: ExpressionTrust;
	timestamp: number;
	/** Overrides the registry duration for transient expressions, in ms. */
	duration: number | null;
	metadata: Record<string, unknown>;
}

/** What a caller of `play()` may pass. It can never produce a fact. */
export interface ExpressionRequest {
	intensity?: ExpressionIntensity;
	message?: string;
	agentId?: string;
	sessionId?: string;
	source?: "user" | "extension";
	duration?: number;
	metadata?: Record<string, unknown>;
}

const FACT_ONLY: ReadonlySet<AgentExpression> = new Set([
	"success",
	"celebrate",
	"error",
	"attention",
]);

export function isFactOnly(expression: AgentExpression): boolean {
	return FACT_ONLY.has(expression);
}

export function isAgentExpression(value: unknown): value is AgentExpression {
	return typeof value === "string" && (AGENT_EXPRESSIONS as readonly string[]).includes(value);
}

let counter = 0;
export function createEventId(now: number): string {
	counter += 1;
	return `x${Math.floor(now).toString(36)}-${counter.toString(36)}`;
}

/** A claimed event, or null when the claim is not allowed. */
export function claimedEvent(
	expression: AgentExpression,
	request: ExpressionRequest,
	now: number,
): ExpressionEvent | null {
	if (isFactOnly(expression)) return null;
	// Extension callers are untrusted JS: a non-finite or negative duration
	// would make the event vanish instantly or never end.
	if (
		request.duration !== undefined &&
		request.duration !== null &&
		(!Number.isFinite(request.duration) || request.duration < 0)
	) {
		return null;
	}
	if (
		request.intensity !== undefined &&
		request.intensity !== null &&
		request.intensity !== "subtle" &&
		request.intensity !== "normal" &&
		request.intensity !== "emphatic"
	) {
		return null;
	}
	const intensity = request.intensity === "emphatic" ? "normal" : (request.intensity ?? "normal");
	return {
		id: createEventId(now),
		expression,
		intensity,
		message: request.message ?? null,
		agentId: request.agentId ?? null,
		sessionId: request.sessionId ?? null,
		source: request.source ?? "extension",
		trust: "claimed",
		timestamp: now,
		duration: request.duration ?? null,
		metadata: request.metadata ?? {},
	};
}

/** A fact. Only the runtime bridge and system code call this. */
export function factEvent(
	expression: AgentExpression,
	init: {
		sessionId: string | null;
		message?: string | null;
		intensity?: ExpressionIntensity;
		source?: "runtime" | "system";
		metadata?: Record<string, unknown>;
	},
	now: number,
): ExpressionEvent {
	return {
		id: createEventId(now),
		expression,
		intensity: init.intensity ?? "normal",
		message: init.message ?? null,
		agentId: null,
		sessionId: init.sessionId,
		source: init.source ?? "runtime",
		trust: "fact",
		timestamp: now,
		duration: null,
		metadata: init.metadata ?? {},
	};
}
