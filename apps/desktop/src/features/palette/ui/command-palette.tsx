import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { commands, commandVersion, subscribeCommands } from "../model/command-registry";
import { rankCommands } from "../model/fuzzy";

interface CommandPaletteProps {
	open: boolean;
	onClose: () => void;
}

/**
 * Command palette (Ctrl/Cmd+K): the primary entry point per design doc §12.1.
 *
 * Keyboard-first: focus lands in the search field, Up/Down move the selection,
 * Enter runs, Escape closes and returns focus to whatever had it before.
 */
export function CommandPalette({ open, onClose }: CommandPaletteProps) {
	const [query, setQuery] = useState("");
	const [selected, setSelected] = useState(0);
	const inputRef = useRef<HTMLInputElement | null>(null);
	const restoreFocus = useRef<HTMLElement | null>(null);

	// Re-render when the registry gains commands: it is external mutable state,
	// so a plain module read would leave an early-opened palette empty.
	const registryVersion = useSyncExternalStore(subscribeCommands, commandVersion);
	// The version is read here so the memo recomputes; the linter cannot see
	// that the registry is external mutable state.
	const ranked = useMemo(() => {
		void registryVersion;
		return rankCommands(commands.all(), query);
	}, [query, registryVersion]);

	// Reset whenever the panel opens, and remember where focus came from.
	useEffect(() => {
		if (!open) return;
		restoreFocus.current = document.activeElement as HTMLElement | null;
		setQuery("");
		setSelected(0);
		// Focus after paint so the element exists.
		const frame = requestAnimationFrame(() => inputRef.current?.focus());
		return () => cancelAnimationFrame(frame);
	}, [open]);

	// Clamp the selection when the result set shrinks.
	useEffect(() => {
		setSelected((current) => (current >= ranked.length ? Math.max(0, ranked.length - 1) : current));
	}, [ranked.length]);

	if (!open) return null;

	const close = (): void => {
		onClose();
		restoreFocus.current?.focus();
	};

	const run = (id: string): void => {
		close();
		void commands.run(id);
	};

	const onKeyDown = (event: React.KeyboardEvent): void => {
		if (event.key === "Escape") {
			event.preventDefault();
			close();
			return;
		}
		if (event.key === "ArrowDown") {
			event.preventDefault();
			setSelected((current) => (ranked.length === 0 ? 0 : (current + 1) % ranked.length));
			return;
		}
		if (event.key === "ArrowUp") {
			event.preventDefault();
			setSelected((current) =>
				ranked.length === 0 ? 0 : (current - 1 + ranked.length) % ranked.length,
			);
			return;
		}
		if (event.key === "Enter") {
			event.preventDefault();
			const command = ranked[selected];
			if (command) run(command.id);
		}
	};

	return (
		<div className="minds-scrim fixed inset-0 z-50 flex items-start justify-center bg-foreground/20 pt-[14vh]">
			{/* A real button so the backdrop is dismissible by keyboard too. */}
			<button
				type="button"
				aria-label="关闭命令面板"
				tabIndex={-1}
				className="absolute inset-0 cursor-default"
				onClick={close}
			/>
			<div
				role="dialog"
				aria-modal="true"
				aria-label="命令面板"
				className="minds-modal-in-emphasized glass-modal relative w-full max-w-lg overflow-hidden rounded-xl border border-border"
				onKeyDown={onKeyDown}
			>
				<input
					ref={inputRef}
					type="text"
					value={query}
					placeholder="搜索命令…"
					aria-label="搜索命令"
					aria-controls="command-list"
					aria-activedescendant={ranked[selected] ? `command-${ranked[selected].id}` : undefined}
					className="w-full border-b border-border bg-transparent px-4 py-3 text-sm outline-none placeholder:text-muted-foreground"
					onChange={(event) => {
						setQuery(event.target.value);
						setSelected(0);
					}}
				/>

				{ranked.length === 0 ? (
					<p className="px-4 py-6 text-center text-2xs text-muted-foreground">没有匹配的命令。</p>
				) : (
					<div id="command-list" role="listbox" className="max-h-[46vh] overflow-y-auto py-1">
						{ranked.map((command, index) => (
							<div key={command.id}>
								<button
									id={`command-${command.id}`}
									type="button"
									role="option"
									aria-selected={index === selected}
									className={
										index === selected
											? "flex w-full items-center gap-3 bg-accent px-4 py-2 text-left"
											: "flex w-full items-center gap-3 px-4 py-2 text-left hover:bg-accent"
									}
									onMouseEnter={() => setSelected(index)}
									onClick={() => run(command.id)}
								>
									<span className="min-w-0 flex-1 truncate text-sm">{command.title}</span>
									<span className="shrink-0 text-2xs text-muted-foreground">{command.group}</span>
									{command.shortcut && (
										<kbd className="shrink-0 rounded border border-border px-1.5 py-0.5 font-mono text-2xs text-muted-foreground">
											{command.shortcut}
										</kbd>
									)}
								</button>
							</div>
						))}
					</div>
				)}

				<div className="flex items-center gap-3 border-t border-border px-4 py-1.5 text-2xs text-muted-foreground">
					<span>↑↓ 选择</span>
					<span>Enter 执行</span>
					<span>Esc 关闭</span>
				</div>
			</div>
		</div>
	);
}
