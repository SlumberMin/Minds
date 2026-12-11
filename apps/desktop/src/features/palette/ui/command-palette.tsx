import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { useModelsStore } from "../../conversation/model/models-store";
import { useSessionListStore } from "../../sessions/model/session-list-store";
import { useToolsStore } from "../../tools/model/tools-store";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";
import { commands, commandVersion, subscribeCommands } from "../model/command-registry";
import { rankCommands } from "../model/fuzzy";
import { recentCommandIds } from "../model/recency";

interface CommandPaletteProps {
	open: boolean;
	onClose: () => void;
}

const FOCUSABLE =
	'button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])';

/**
 * Command palette (Ctrl/Cmd+K): the primary entry point per design doc §12.1.
 *
 * Keyboard-first: focus lands in the search field, Up/Down move the selection,
 * Enter runs, Escape closes and returns focus to whatever had it before.
 *
 * A row that cannot run says why instead of going grey in silence, and Enter on
 * it does nothing — a disabled row that still fires is worse than no row.
 */
export function CommandPalette({ open, onClose }: CommandPaletteProps) {
	const [query, setQuery] = useState("");
	const [selected, setSelected] = useState(0);
	const inputRef = useRef<HTMLInputElement | null>(null);
	const dialogRef = useRef<HTMLDivElement | null>(null);
	const restoreFocus = useRef<HTMLElement | null>(null);

	// Re-render when the registry gains commands: it is external mutable state,
	// so a plain module read would leave an early-opened palette empty.
	const registryVersion = useSyncExternalStore(subscribeCommands, commandVersion);
	// The live sources read these stores when the registry is asked, so a change
	// in any of them changes what the list should show.
	const sessions = useSessionListStore((state) => state.sessions);
	const models = useModelsStore((state) => state.models);
	const workspaces = useWorkspaceStore((state) => state.workspaces);
	const tools = useToolsStore((state) => state.tools);
	// The version is read here so the memo recomputes; the linter cannot see
	// that the registry is external mutable state.
	const ranked = useMemo(() => {
		void registryVersion;
		void sessions;
		void models;
		void workspaces;
		void tools;
		void open;
		return rankCommands(commands.all(), query, recentCommandIds());
	}, [query, registryVersion, sessions, models, workspaces, tools, open]);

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

	// Opening the palette is the moment its live entries may be stale: the
	// session index is only read by the sidebar, and the model catalog by the
	// header picker, so nothing has asked for them in this view yet.
	useEffect(() => {
		if (!open) return;
		if (useSessionListStore.getState().phase === "idle") {
			void useSessionListStore.getState().load();
		}
		void useModelsStore.getState().load();
		void useWorkspaceStore.getState().load();
		void useToolsStore.getState().load();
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
			if (command && command.disabled === null) run(command.id);
			return;
		}
		if (event.key === "Tab") {
			// Without this, Tab walks out of the dialog into the shell behind the
			// scrim — a modal that lets the keyboard leave is not a modal.
			const focusables = dialogRef.current?.querySelectorAll<HTMLElement>(FOCUSABLE);
			if (!focusables || focusables.length === 0) return;
			const first = focusables[0];
			const last = focusables[focusables.length - 1];
			if (first === undefined || last === undefined) return;
			if (event.shiftKey && document.activeElement === first) {
				event.preventDefault();
				last.focus();
			} else if (!event.shiftKey && document.activeElement === last) {
				event.preventDefault();
				first.focus();
			}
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
				ref={dialogRef}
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
					placeholder="搜索命令、对话、模型…"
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
									aria-disabled={command.disabled === null ? undefined : true}
									className={rowClass(index === selected, command.disabled !== null)}
									onMouseEnter={() => setSelected(index)}
									onClick={() => {
										if (command.disabled === null) run(command.id);
									}}
								>
									<span className="min-w-0 flex-1 truncate text-sm">{command.title}</span>
									<span className="shrink-0 text-2xs text-muted-foreground">{command.group}</span>
									{command.disabled !== null ? (
										<span className="shrink-0 text-2xs text-muted-foreground">
											{command.disabled}
										</span>
									) : (
										command.shortcut && (
											<kbd className="shrink-0 rounded border border-border px-1.5 py-0.5 font-mono text-2xs text-muted-foreground">
												{command.shortcut}
											</kbd>
										)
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

function rowClass(selected: boolean, disabled: boolean): string {
	return `flex w-full items-center gap-3 px-4 py-2 text-left ${
		selected ? "bg-accent" : "hover:bg-accent"
	} ${disabled ? "opacity-60" : ""}`;
}
