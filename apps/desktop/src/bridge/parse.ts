/**
 * Shared field parsers for bridge snapshots.
 *
 * Every bridge module hand-rolls the same "expected an object / a string /
 * an array" checks against its Rust mirror type. These helpers carry the
 * identical error messages, so call sites keep their current failure text
 * while the boilerplate lives in one place.
 */

export function asRecord(value: unknown, path: string): Record<string, unknown> {
	if (typeof value !== "object" || value === null) {
		throw new Error(`${path}: expected an object`);
	}
	return value as Record<string, unknown>;
}

export function asStringField(field: Record<string, unknown>, key: string, path: string): string {
	const value = field[key];
	if (typeof value !== "string") throw new Error(`${path}.${key}: expected a string`);
	return value;
}

export function asStringArrayField(
	field: Record<string, unknown>,
	key: string,
	path: string,
): string[] {
	const value = field[key];
	if (value === undefined) return [];
	if (!Array.isArray(value)) throw new Error(`${path}.${key}: expected an array`);
	return value.map((item, index) => {
		if (typeof item !== "string") throw new Error(`${path}.${key}[${index}]: expected a string`);
		return item;
	});
}

export function asArrayField(field: Record<string, unknown>, key: string, path: string): unknown[] {
	const value = field[key];
	if (!Array.isArray(value)) throw new Error(`${path}.${key}: expected an array`);
	return value;
}

export function asNullableStringField(
	field: Record<string, unknown>,
	key: string,
	path: string,
): string | null {
	const value = field[key];
	if (value === null || value === undefined) return null;
	if (typeof value !== "string") throw new Error(`${path}.${key}: expected a string or null`);
	return value;
}

export function asNumberField(field: Record<string, unknown>, key: string, path: string): number {
	const value = field[key];
	if (typeof value !== "number" || !Number.isFinite(value)) {
		throw new Error(`${path}.${key}: expected a number`);
	}
	return value;
}

export function asBooleanField(field: Record<string, unknown>, key: string, path: string): boolean {
	const value = field[key];
	if (typeof value !== "boolean") throw new Error(`${path}.${key}: expected a boolean`);
	return value;
}
