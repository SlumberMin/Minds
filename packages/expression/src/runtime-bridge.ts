/**
 * RuntimeEvent → ExpressionEvent. Read-only: it observes the runtime and never
 * writes task state. Every event it produces is a fact, because it is derived
 * from what the runtime reported, not from what the agent said about itself.
 *
 * Celebrate is reserved for a verifiable recovery: a clean, tool-using turn
 * right after a turn that failed or had failing tools.
 */

import type { RuntimeEvent } from "@minds/runtime-contract";
import {
	type AgentExpression,
	type ExpressionEvent,
	type ExpressionIntensity,
	factEvent,
} from "./protocol";

export interface RuntimeBridge {
	translate(event: RuntimeEvent, now: number): ExpressionEvent[];
	/** The user answered a pending question or approval. */
	requestAnswered(now: number): ExpressionEvent[];
}

export function createRuntimeBridge(sessionId: string | null): RuntimeBridge {
	let greeted = false;
	let inTurn = false;
	const running = new Set<string>();
	const awaiting = new Set<string>();
	let uiPending = 0;
	let turnTools = 0;
	let turnFailures = 0;
	let lastTurnRough = false;
	let shown: { expression: AgentExpression; intensity: ExpressionIntensity } = {
		expression: "idle",
		intensity: "normal",
	};

	const fact = (
		expression: AgentExpression,
		now: number,
		init: { message?: string | null; intensity?: ExpressionIntensity } = {},
	) => factEvent(expression, { sessionId, ...init }, now);

	/** Sustained state: emitted only when it actually changes. */
	const settle = (
		expression: AgentExpression,
		now: number,
		intensity: ExpressionIntensity = "normal",
	): ExpressionEvent[] => {
		if (shown.expression === expression && shown.intensity === intensity) return [];
		shown = { expression, intensity };
		return [fact(expression, now, { intensity })];
	};

	const resume = (now: number): ExpressionEvent[] => {
		if (awaiting.size + uiPending > 0) return settle("attention", now);
		if (running.size > 0) {
			const intensity = running.size >= 3 ? "emphatic" : running.size === 1 ? "subtle" : "normal";
			return settle("working", now, intensity);
		}
		return settle(inTurn ? "thinking" : "idle", now);
	};

	const endTurn = (): void => {
		inTurn = false;
		running.clear();
		awaiting.clear();
		uiPending = 0;
	};

	return {
		translate(event, now) {
			switch (event.type) {
				case "bound":
					if (greeted) return [];
					greeted = true;
					return [fact("greeting", now)];
				case "turn-started":
					inTurn = true;
					turnTools = 0;
					turnFailures = 0;
					return resume(now);
				case "message-updated":
					return event.role === "assistant" && inTurn ? resume(now) : [];
				case "tool-call": {
					const call = event.event;
					if (call.phase === "started" || call.phase === "updated") {
						if (!running.has(call.callId)) {
							running.add(call.callId);
							if (call.phase === "started") turnTools += 1;
						}
						awaiting.delete(call.callId);
					} else if (call.phase === "requires-action") {
						awaiting.add(call.callId);
					} else {
						running.delete(call.callId);
						awaiting.delete(call.callId);
						const failed =
							(typeof call.error === "string" && call.error.length > 0) ||
							(typeof call.exitCode === "number" && call.exitCode !== 0);
						if (failed) turnFailures += 1;
					}
					return resume(now);
				}
				case "ui-requested":
					uiPending += 1;
					return resume(now);
				case "turn-yielded": {
					endTurn();
					const out = settle("idle", now);
					if (event.status === "failed") {
						lastTurnRough = true;
						return [...out, fact("error", now, { message: "这一轮没有成功完成。" })];
					}
					if (event.status === "aborted") return out;
					if (turnFailures > 0) {
						lastTurnRough = true;
						return out;
					}
					const recovered = lastTurnRough && turnTools > 0;
					lastTurnRough = false;
					return [
						...out,
						recovered
							? fact("celebrate", now, {
									intensity: "emphatic",
									message: "问题解决了，这次很顺利！",
								})
							: fact("success", now),
					];
				}
				case "session-settled":
					return inTurn ? [] : resume(now);
				case "notice":
					return event.notice.level === "error"
						? [fact("error", now, { message: event.notice.message })]
						: [];
				case "stopped": {
					endTurn();
					const out = settle("idle", now);
					return event.reason === "crashed"
						? [...out, fact("error", now, { message: "AI 引擎意外退出。" })]
						: out;
				}
				default:
					return [];
			}
		},
		requestAnswered(now) {
			uiPending = Math.max(0, uiPending - 1);
			return resume(now);
		},
	};
}
