/** Pure helpers for the MCP server form. Kept out of the component so they can
 * be tested without rendering React. */

/** Parse `KEY=value` lines, dropping anything malformed rather than guessing. */
export function parsePairs(text: string): [string, string][] {
	return text
		.split("\n")
		.map((line) => line.trim())
		.filter((line) => line !== "")
		.flatMap((line): [string, string][] => {
			const separator = line.indexOf("=");
			if (separator <= 0) return [];
			return [[line.slice(0, separator).trim(), line.slice(separator + 1).trim()]];
		});
}

/** Split a newline-separated argument list into non-empty arguments. */
export function parseArgs(text: string): string[] {
	return text
		.split("\n")
		.map((line) => line.trim())
		.filter((line) => line !== "");
}

/** A server name OMP's schema accepts: `^[a-zA-Z0-9_.-]{1,100}$`. */
export function validServerName(name: string): boolean {
	return /^[a-zA-Z0-9_.-]{1,100}$/.test(name);
}
