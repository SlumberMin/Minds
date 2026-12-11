/**
 * Command registry.
 *
 * Deliberately split from the palette view and from the feature domains: each
 * domain registers its own commands, and the palette only knows ids, titles and
 * an `run` closure. That keeps this file small (the reference implementation is
 * a 2197-line monolith) and means adding a command never touches the palette.
 */
import { recordCommandUse } from "./recency";

export type CommandGroup = "会话" | "模型" | "工作区" | "设置" | "工具" | "帮助";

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
	/**
	 * Why the command cannot run right now, or `null` when it can.
	 *
	 * A reason rather than a boolean: a greyed-out row the user cannot explain
	 * reads as a bug, and the reason is usually one sentence ("先打开一个对话").
	 */
	disabledReason?: () => string | null;
	/**
	 * Listed only while searching, or when it is a recent command.
	 *
	 * Sessions and models are unbounded; browsing them would bury the commands
	 * people actually reach for.
	 */
	searchOnly?: boolean;
}

/** Commands that exist because some state does — sessions, models, folders. */
export type CommandSource = () => CommandDefinition[];

export class CommandRegistry {
	#commands = new Map<string, CommandDefinition>();
	#sources = new Set<CommandSource>();

	register(command: CommandDefinition): void {
		// Last registration wins: a domain may replace a default with a
		// context-aware version by re-registering the same id.
		this.#commands.set(command.id, command);
	}

	registerAll(commands: readonly CommandDefinition[]): void {
		for (const command of commands) this.register(command);
	}

	/** Add a source of live commands; returns the function that removes it. */
	addSource(source: CommandSource): () => void {
		this.#sources.add(source);
		return () => {
			this.#sources.delete(source);
		};
	}

	get(id: string): CommandDefinition | undefined {
		return this.all().find((command) => command.id === id);
	}

	all(): CommandDefinition[] {
		const merged = new Map(this.#commands);
		// Sources win: they are the context-aware version of an id.
		for (const source of this.#sources) {
			for (const command of source()) merged.set(command.id, command);
		}
		return [...merged.values()];
	}

	size(): number {
		return this.all().length;
	}

	clear(): void {
		this.#commands.clear();
		this.#sources.clear();
	}

	/**
	 * Run a command by id. Unknown ids are ignored, so a stale shortcut is safe.
	 *
	 * Returns whether it ran: a command that cannot run right now says so and
	 * does nothing, which is what a disabled row promises.
	 */
	async run(id: string): Promise<boolean> {
		const command = this.get(id);
		if (!command) return false;
		if (command.disabledReason?.()) return false;
		recordCommandUse(id);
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
