/**
 * A JSON value as it crosses a process boundary.
 *
 * Runtime payloads (tool inputs, notices) are untrusted: they are validated as
 * `JsonValue` first and only handed to UI components as opaque data.
 */
export type JsonValue =
	| string
	| number
	| boolean
	| null
	| JsonValue[]
	| { [key: string]: JsonValue };

export function isJsonValue(value: unknown, depth = 0): value is JsonValue {
	if (depth > 64) return false;
	if (value === null) return true;
	switch (typeof value) {
		case "string":
		case "boolean":
			return true;
		case "number":
			return Number.isFinite(value);
		case "object": {
			if (Array.isArray(value)) {
				return value.every((item) => isJsonValue(item, depth + 1));
			}
			return Object.values(value as Record<string, unknown>).every((item) =>
				isJsonValue(item, depth + 1),
			);
		}
		default:
			return false;
	}
}
