/**
 * Shared parsing primitives. Untrusted input is walked by these helpers only, so
 * every failure carries a JSON-ish path.
 */
import { THINKING_LEVELS, type ThinkingLevel } from "./domain";

/** One thinking-level selector, or null when the model has none. */
export function parseThinkingLevel(value: unknown, path: string): ThinkingLevel | null {
	return value === null ? null : asEnum(value, path, THINKING_LEVELS);
}

/** Every selector the active model accepts, in runtime order. */
export function parseThinkingLevels(value: unknown, path: string): ThinkingLevel[] {
	return asArray(value, path).map((level, index) =>
		asEnum(level, `${path}[${index}]`, THINKING_LEVELS),
	);
}

import { isJsonValue, type JsonValue } from "./json";

export class ContractViolation extends Error {
	constructor(
		readonly path: string,
		message: string,
	) {
		super(`${path}: ${message}`);
		this.name = "ContractViolation";
	}
}

export type Obj = Record<string, unknown>;

export function fail(path: string, message: string): never {
	throw new ContractViolation(path, message);
}

export function asObject(value: unknown, path: string): Obj {
	if (typeof value !== "object" || value === null || Array.isArray(value)) {
		fail(path, "expected object");
	}
	return value as Obj;
}

export function asString(value: unknown, path: string): string {
	if (typeof value !== "string") fail(path, "expected string");
	return value;
}

export function asNullableString(value: unknown, path: string): string | null {
	if (value === null || value === undefined) return null;
	return asString(value, path);
}

export function asBoolean(value: unknown, path: string): boolean {
	if (typeof value !== "boolean") fail(path, "expected boolean");
	return value;
}

export function asNumber(value: unknown, path: string): number {
	if (typeof value !== "number" || !Number.isFinite(value)) fail(path, "expected finite number");
	return value;
}

export function asArray(value: unknown, path: string): unknown[] {
	if (!Array.isArray(value)) fail(path, "expected array");
	return value;
}

export function asStringArray(value: unknown, path: string): string[] {
	return asArray(value, path).map((item, index) => asString(item, `${path}[${index}]`));
}

export function asEnum<const T extends readonly string[]>(
	value: unknown,
	path: string,
	allowed: T,
): T[number] {
	const text = asString(value, path);
	if (!(allowed as readonly string[]).includes(text)) {
		fail(path, `expected one of ${allowed.join(" | ")}, got ${JSON.stringify(text)}`);
	}
	return text as T[number];
}

export function asJson(value: unknown, path: string): JsonValue {
	if (!isJsonValue(value)) fail(path, "expected JSON value");
	return value;
}

export function required<T>(object: Obj, key: string, path: string): T {
	if (!(key in object)) fail(`${path}.${key}`, "missing field");
	return object[key] as T;
}
