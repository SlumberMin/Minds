import type { AgentExpression } from "./protocol";

/** Sustained expressions describe what is going on; transient ones mark a moment. */
export type ExpressionKind = "sustained" | "transient";
export type ExpressionRenderer = "canvas" | "rive";

export interface ExpressionDefinition {
	name: AgentExpression;
	kind: ExpressionKind;
	/** Higher interrupts lower. */
	priority: number;
	/** How long a transient expression plays, in ms. Ignored for sustained. */
	duration: number;
	/** Minimum gap between two plays of the same transient expression, in ms. */
	cooldown: number;
	renderer: ExpressionRenderer;
	version: number;
}

const define = (
	name: AgentExpression,
	kind: ExpressionKind,
	priority: number,
	duration = 0,
	cooldown = 0,
): ExpressionDefinition => ({
	name,
	kind,
	priority,
	duration,
	cooldown,
	renderer: "canvas",
	version: 1,
});

export const EXPRESSION_REGISTRY: Readonly<Record<AgentExpression, ExpressionDefinition>> = {
	error: define("error", "transient", 6, 2400, 800),
	attention: define("attention", "sustained", 6),
	celebrate: define("celebrate", "transient", 5, 2800, 60_000),
	success: define("success", "transient", 4, 1500, 800),
	working: define("working", "sustained", 3),
	thinking: define("thinking", "sustained", 2),
	greeting: define("greeting", "transient", 1, 2300, 30 * 60_000),
	idle: define("idle", "sustained", 0),
};

export function priorityOf(expression: AgentExpression): number {
	return EXPRESSION_REGISTRY[expression].priority;
}
