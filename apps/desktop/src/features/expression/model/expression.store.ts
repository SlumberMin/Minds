/**
 * Live expression state for the open session. Fed by the conversation store
 * with the same RuntimeEvents it reduces; never writes back. Any failure in
 * here is swallowed: an animation must not break the runtime stream.
 */

import type { ExpressionEvent } from "@minds/expression";
import {
	type ActiveExpression,
	createRuntimeBridge,
	currentExpression,
	initialScheduler,
	nextDeadline,
	type RuntimeBridge,
	resetScheduler,
	type SchedulerState,
	schedule,
} from "@minds/expression";
import type { RuntimeEvent } from "@minds/runtime-contract";
import { create } from "zustand";

interface ExpressionStore {
	active: ActiveExpression;
}

export const useExpressionStore = create<ExpressionStore>()(() => ({
	active: currentExpression(initialScheduler(), 0),
}));

let bridge: RuntimeBridge | null = null;
let bridgeSession: string | null = null;
let scheduler: SchedulerState = initialScheduler();
let timer: ReturnType<typeof setTimeout> | null = null;

function publish(): void {
	const now = performance.now();
	const active = currentExpression(scheduler, now);
	const previous = useExpressionStore.getState().active;
	if (previous.eventId !== active.eventId || previous.expression !== active.expression) {
		useExpressionStore.setState({ active });
	} else if (previous.message !== active.message || previous.intensity !== active.intensity) {
		useExpressionStore.setState({ active });
	}
	if (timer) clearTimeout(timer);
	timer = null;
	const deadline = nextDeadline(scheduler, now);
	if (deadline !== null) timer = setTimeout(publish, deadline - now + 16);
}

function push(events: ExpressionEvent[]): void {
	if (events.length === 0) return;
	const now = performance.now();
	for (const event of events) scheduler = schedule(scheduler, event, now);
	publish();
}

/** Release sticky states (especially a pending confirmation) with their session. */
export function resetExpression(): void {
	bridge = null;
	bridgeSession = null;
	scheduler = resetScheduler(scheduler);
	publish();
}

function bridgeFor(sessionId: string | null): RuntimeBridge {
	if (!bridge || bridgeSession !== sessionId) {
		bridge = createRuntimeBridge(sessionId);
		bridgeSession = sessionId;
		scheduler = resetScheduler(scheduler);
	}
	return bridge;
}

export function feedExpression(event: RuntimeEvent, sessionId: string | null): void {
	try {
		push(bridgeFor(sessionId).translate(event, performance.now()));
	} catch {
		// Expression is decoration over facts; the stream goes on without it.
	}
}

export function expressionAnswered(): void {
	try {
		if (bridge) push(bridge.requestAnswered(performance.now()));
	} catch {
		// See feedExpression.
	}
}
