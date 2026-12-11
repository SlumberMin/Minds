/**
 * Expression scheduler. Pure: the caller owns the clock and the state.
 *
 * One sustained slot (what the agent is doing) and one transient slot (a
 * moment on top of it). When the moment ends, the sustained state shows
 * again — a success during a long task falls back to "working", not "idle".
 * The scheduler never reads or writes task state; it only decides what to show.
 */

import type { AgentExpression, ExpressionEvent, ExpressionIntensity } from "./protocol";
import { EXPRESSION_REGISTRY, priorityOf } from "./registry";

/** Repeats of one expression inside this window merge into the playing one. */
export const MERGE_WINDOW_MS = 250;

export interface ActiveExpression {
	expression: AgentExpression;
	intensity: ExpressionIntensity;
	message: string | null;
	eventId: string | null;
	/** When this expression started; kept across updates so motion does not restart. */
	since: number;
}

export interface SchedulerState {
	sustained: ActiveExpression | null;
	transient: (ActiveExpression & { until: number }) | null;
	lastAt: Partial<Record<AgentExpression, number>>;
}

export const IDLE: ActiveExpression = {
	expression: "idle",
	intensity: "normal",
	message: null,
	eventId: null,
	since: 0,
};

export function initialScheduler(): SchedulerState {
	return { sustained: null, transient: null, lastAt: {} };
}

function toActive(event: ExpressionEvent, now: number): ActiveExpression {
	return {
		expression: event.expression,
		intensity: event.intensity,
		message: event.message,
		eventId: event.id,
		since: now,
	};
}

function playing(state: SchedulerState, now: number) {
	return state.transient && now < state.transient.until ? state.transient : null;
}

export function schedule(
	state: SchedulerState,
	event: ExpressionEvent,
	now: number,
): SchedulerState {
	const definition = EXPRESSION_REGISTRY[event.expression];
	const lastAt = { ...state.lastAt, [event.expression]: now };

	if (definition.kind === "sustained") {
		if (event.expression === "idle") return { ...state, sustained: null, lastAt };
		const previous = state.sustained;
		const sustained =
			previous && previous.expression === event.expression
				? {
						...previous,
						intensity: event.intensity,
						message: event.message ?? previous.message,
						eventId: event.id,
					}
				: toActive(event, now);
		return { ...state, sustained, lastAt };
	}

	const current = playing(state, now);
	const last = state.lastAt[event.expression];
	if (last !== undefined && now - last < Math.max(definition.cooldown, MERGE_WINDOW_MS)) {
		if (current && current.expression === event.expression && event.message) {
			return { ...state, transient: { ...current, message: event.message } };
		}
		return state;
	}
	if (current && priorityOf(current.expression) > definition.priority) return state;

	const duration = event.duration ?? definition.duration;
	return { ...state, transient: { ...toActive(event, now), until: now + duration }, lastAt };
}

/** What should be on screen right now. */
export function currentExpression(state: SchedulerState, now: number): ActiveExpression {
	const moment = playing(state, now);
	const sustained = state.sustained;
	if (moment && (!sustained || priorityOf(moment.expression) >= priorityOf(sustained.expression))) {
		return moment;
	}
	return sustained ?? IDLE;
}

/** When the caller should look again, or null when nothing will change by itself. */
export function nextDeadline(state: SchedulerState, now: number): number | null {
	const moment = playing(state, now);
	return moment ? moment.until : null;
}

/** Drop everything except cooldown memory (session stopped, agent switched). */
export function resetScheduler(state: SchedulerState): SchedulerState {
	return { sustained: null, transient: null, lastAt: state.lastAt };
}
