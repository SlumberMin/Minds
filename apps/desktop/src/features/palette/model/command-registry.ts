/**
 * Command registry.
 *
 * Deliberately split from the palette view and from the feature domains: each
 * domain registers its own commands, and the palette only knows ids, titles and
 * an `run` closure. That keeps this file small (the reference implementation is
 * a 2197-line monolith) and means adding a command never touches the palette.
 */

export type CommandGroup = "会话" | "模型" | "工作区" | "设置" | "帮助";

export interface CommandDefinition {
	/** Stable id, `domain.action`, used for tests and recency tracking. */
	id: string;
	title: string;
	group: CommandGroup;
	/** Extra search terms, including English aliases. */
	keywords?: readonly string[];
	/** Displayed shortcut, e.g. `Ctrl/Cmd K`. Display only. */
	shortcut?: string;
	/** Runs the command. May be async; the palette closes first. */
	run: () => void | Promise<void>;
	/** When false the command is listed as disabled. */
	enabled?: () => boolean;
}

export class CommandRegistry {
	#commands = new Map<string, CommandDefinition>();

	register(command: CommandDefinition): void {
		// Last registration wins: a domain may replace a default with a
		// context-aware version by re-registering the same id.
		this.#commands.set(command.id, command);
	}

	registerAll(commands: readonly CommandDefinition[]): void {
		for (const command of commands) this.register(command);
	}

	get(id: string): CommandDefinition | undefined {
		return this.#commands.get(id);
	}

	all(): CommandDefinition[] {
		return [...this.#commands.values()];
	}

	size(): number {
		return this.#commands.size;
	}

	clear(): void {
		this.#commands.clear();
	}

	/** Run a command by id. Unknown ids are ignored, so a stale shortcut is safe. */
	async run(id: string): Promise<boolean> {
		const command = this.#commands.get(id);
		if (!command) return false;
		if (command.enabled && !command.enabled()) return false;
		await command.run();
		return true;
	}
}

/**
 * The app-wide registry.
 *
 * Kept as a module singleton (commands are not React state), plus a `version`
 * counter components subscribe to. Without the counter a palette opened before
 * registration would keep rendering an empty list, because the registry is
 * mutable state that no re-render is tied to.
 */
export const commands = new CommandRegistry();

let version = 0;
const listeners = new Set<() => void>();

export function commandVersion(): number {
	return version;
}

export function subscribeCommands(listener: () => void): () => void {
	listeners.add(listener);
	return () => listeners.delete(listener);
}

/** Announce that the registry changed. Called by `registerAll` users. */
export function notifyCommandsChanged(): void {
	version += 1;
	for (const listener of listeners) listener();
}
