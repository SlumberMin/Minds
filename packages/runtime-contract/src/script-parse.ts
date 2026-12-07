/**
 * Event script validation. Scripts come from fixture files (trusted only in the
 * sense that they are committed); they are still parsed rather than cast so a
 * hand-edited script fails loudly with a path instead of at replay time.
 */
import type { RuntimeEvent } from "./domain";
import type { EventScript, ExpectMatch, ScriptFault, ScriptStep } from "./script";
import { parseRuntimeEvent } from "./validate-event";
import { fail } from "./validate-primitives";
import { parseRuntimeDescriptor } from "./validate-runtime";

function asObject(value: unknown, path: string): Record<string, unknown> {
	if (typeof value !== "object" || value === null || Array.isArray(value)) {
		fail(path, "expected object");
	}
	return value as Record<string, unknown>;
}

function asString(value: unknown, path: string): string {
	if (typeof value !== "string") fail(path, "expected string");
	return value;
}

function asNullableString(value: unknown, path: string): string | null {
	if (value === null || value === undefined) return null;
	return asString(value, path);
}

function asNonNegativeNumber(value: unknown, path: string): number {
	if (typeof value !== "number" || !Number.isFinite(value) || value < 0) {
		fail(path, "expected non-negative finite number");
	}
	return value;
}

function parseExpectMatch(value: unknown, path: string): ExpectMatch {
	const object = asObject(value, path);
	const kind = asString(object.kind, `${path}.kind`);
	switch (kind) {
		case "prompt":
		case "steer":
			return {
				kind,
				textContains: asNullableString(object.textContains, `${path}.textContains`),
			};
		case "answer-ui":
			return {
				kind,
				requestId: asNullableString(object.requestId, `${path}.requestId`),
			};
		case "switch-model":
			return { kind, modelId: asNullableString(object.modelId, `${path}.modelId`) };
		case "abort":
			return { kind };
		default:
			fail(`${path}.kind`, `unknown command matcher ${JSON.stringify(kind)}`);
	}
}

function parseFault(value: unknown, path: string): ScriptFault {
	const kind = asString(value, path);
	if (kind !== "crash" && kind !== "hang" && kind !== "unknown-event") {
		fail(path, `unknown fault ${JSON.stringify(kind)}`);
	}
	return kind;
}

function parseStep(value: unknown, path: string): ScriptStep {
	const object = asObject(value, path);
	const kind = asString(object.kind, `${path}.kind`);
	switch (kind) {
		case "expect":
			return { kind, match: parseExpectMatch(object.match, `${path}.match`) };
		case "delay":
			return { kind, ms: asNonNegativeNumber(object.ms, `${path}.ms`) };
		case "emit":
			return { kind, event: parseRuntimeEvent(object.event, `${path}.event`) as RuntimeEvent };
		case "fault":
			return { kind, fault: parseFault(object.fault, `${path}.fault`) };
		default:
			fail(`${path}.kind`, `unknown step kind ${JSON.stringify(kind)}`);
	}
}

export function parseEventScript(value: unknown, path = "script"): EventScript {
	const object = asObject(value, path);
	const steps = object.steps;
	if (!Array.isArray(steps)) fail(`${path}.steps`, "expected array");
	return {
		name: asString(object.name, `${path}.name`),
		description: asString(object.description, `${path}.description`),
		runtime: parseRuntimeDescriptor(object.runtime, `${path}.runtime`),
		steps: steps.map((step, index) => parseStep(step, `${path}.steps[${index}]`)),
	};
}
