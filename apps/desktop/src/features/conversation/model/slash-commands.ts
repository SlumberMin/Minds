import type { SlashCommand } from "@minds/runtime-contract";

/**
 * The runtime's slash-command catalog, filtered as the user types.
 *
 * Matching is on the name first and the description second: someone typing
 * `/mod` means the command named `model`, not every command whose description
 * mentions moderation. Prefix beats substring for the same reason.
 */
export interface SlashMatch {
	command: SlashCommand;
	/** True when the current query is a prefix of the name. */
	exactPrefix: boolean;
}

/** Whether the draft is a slash command being typed (and not yet sent). */
export function isSlashQuery(draft: string): boolean {
	// Only the first line, and only when the slash starts it: a `/` mid-sentence
	// is a path or a date, not a command.
	const firstLine = draft.split("\n")[0] ?? "";
	return firstLine.startsWith("/") && !firstLine.includes(" ");
}

/** The command name being typed, without the leading slash. */
export function slashQuery(draft: string): string {
	const firstLine = draft.split("\n")[0] ?? "";
	return firstLine.startsWith("/") ? firstLine.slice(1).trim().toLowerCase() : "";
}

/**
 * Rank commands against a query.
 *
 * An empty query lists everything, which is what a user expects right after
 * typing `/`: the catalog is the menu.
 */
export function rankSlashCommands(
	commands: readonly SlashCommand[],
	query: string,
	limit = 8,
): SlashMatch[] {
	const needle = query.trim().toLowerCase();
	const matches: SlashMatch[] = [];

	for (const command of commands) {
		const name = command.name.toLowerCase();
		if (needle.length === 0) {
			matches.push({ command, exactPrefix: true });
			continue;
		}
		const prefix = name.startsWith(needle);
		const aliasPrefix = command.aliases.some((alias) => alias.toLowerCase().startsWith(needle));
		const contains =
			name.includes(needle) || (command.description ?? "").toLowerCase().includes(needle);
		if (prefix || aliasPrefix) {
			matches.push({ command, exactPrefix: true });
		} else if (contains) {
			matches.push({ command, exactPrefix: false });
		}
	}

	// Stable within each group: the runtime's own order is meaningful (builtins
	// first), so only the prefix/contains split reorders.
	matches.sort((left, right) => {
		if (left.exactPrefix !== right.exactPrefix) return left.exactPrefix ? -1 : 1;
		return 0;
	});
	return matches.slice(0, limit);
}

/**
 * Whether the draft already names a command and is ready to send.
 *
 * `/model` alone is a command with no argument; `/model gpt` is the same command
 * with one. Both are sent as text — the runtime parses them, and duplicating that
 * parsing here would be a second grammar to keep in sync.
 */
export function isCompleteCommand(draft: string, commands: readonly SlashCommand[]): boolean {
	if (!draft.startsWith("/")) return false;
	const name = draft.slice(1).split(/\s/)[0]?.toLowerCase() ?? "";
	if (name.length === 0) return false;
	return commands.some(
		(command) =>
			command.name.toLowerCase() === name ||
			command.aliases.some((alias) => alias.toLowerCase() === name),
	);
}

/** `name + argument hint`, for a menu row. */
export function commandLabel(command: SlashCommand): string {
	return command.argumentHint ? `${command.name} ${command.argumentHint}` : command.name;
}
