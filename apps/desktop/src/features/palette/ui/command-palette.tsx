import { Search } from "lucide-react";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { useModelsStore } from "../../conversation/model/models-store";
import { useSessionListStore } from "../../sessions/model/session-list-store";
import { useToolsStore } from "../../tools/model/tools-store";
import { useWorkspaceStore } from "../../workspace/model/workspace-store";
import { commands, commandVersion, subscribeCommands } from "../model/command-registry";
import { rankCommands } from "../model/fuzzy";
import { recentCommandIds } from "../model/recency";
import { highlightParts, sectionsOf } from "./palette-sections";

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
	const { sections, ranked } = useMemo(() => {
		void registryVersion;
		void sessions;
		void models;
		void workspaces;
		void tools;
		void open;
		const recent = recentCommandIds();
		const grouped = sectionsOf(rankCommands(commands.all(), query, recent), query, recent);
		// The keyboard walks the list in on-screen order, section by section.
		return { sections: grouped, ranked: grouped.flatMap((section) => section.items) };
	}, [query, registryVersion, sessions, models, workspaces, tools, open]);
	const indexOf = new Map(ranked.map((command, index) => [command.id, index]));

	// Keep the selected row in view as the arrow keys move past the edge.
	const selectedId = ranked[selected]?.id;
	useEffect(() => {
		if (!selectedId) return;
		document.getElementById(`command-${selectedId}`)?.scrollIntoView({ block: "nearest" });
	}, [selectedId]);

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
				className="minds-modal-in-emphasized glass-modal palette-panel relative w-full max-w-xl overflow-hidden rounded-2xl border border-border"
				onKeyDown={onKeyDown}
			>
				<Search
					size={16}
					strokeWidth={1.65}
					aria-hidden="true"
					className="pointer-events-none absolute top-3.5 left-4 text-muted-foreground"
				/>
				<input
					ref={inputRef}
					type="text"
					value={query}
					placeholder="搜索命令、对话、模型…"
					aria-label="搜索命令"
					aria-controls="command-list"
					aria-activedescendant={ranked[selected] ? `command-${ranked[selected].id}` : undefined}
					className="h-11 w-full border-b border-border bg-transparent pr-4 pl-11 text-sm outline-none placeholder:text-muted-foreground"
					onChange={(event) => {
						setQuery(event.target.value);
						setSelected(0);
					}}
				/>

				{ranked.length === 0 ? (
					<div className="minds-enter flex flex-col items-center gap-1 px-4 py-8 text-center">
						<p className="text-xs text-foreground">没有匹配「{query.trim()}」的命令</p>
						<p className="text-2xs text-muted-foreground">
							换个关键词，或用拼音首字母试试，例如 xjhh。
						</p>
					</div>
				) : (
					<div
						id="command-list"
						role="listbox"
						aria-label="命令"
						className="max-h-[46vh] overflow-y-auto p-1.5"
					>
						{sections.map((section) => (
							// biome-ignore lint/a11y/useSemanticElements: listbox option groups must be role="group"; <fieldset> is a form control, not a listbox child
							<div key={section.key} role="group" aria-labelledby={`palette-${section.key}`}>
								<div
									id={`palette-${section.key}`}
									className="px-2.5 pt-2 pb-1 text-2xs font-medium tracking-wide text-muted-foreground"
								>
									{section.label}
								</div>
								{section.items.map((command) => {
									const index = indexOf.get(command.id) ?? 0;
									return (
										<button
											key={command.id}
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
											<span className="min-w-0 flex-1 truncate text-sm" title={command.title}>
												{highlightParts(command.title, query).map((part) =>
													part.match ? (
														<mark key={part.key} className="palette-match">
															{part.text}
														</mark>
													) : (
														<span key={part.key}>{part.text}</span>
													),
												)}
											</span>
											{command.disabled !== null ? (
												<span className="max-w-[45%] shrink-0 truncate text-2xs text-muted-foreground">
													{command.disabled}
												</span>
											) : (
												command.shortcut && (
													<kbd className="palette-kbd shrink-0">{command.shortcut}</kbd>
												)
											)}
										</button>
									);
								})}
							</div>
						))}
					</div>
				)}

				<div className="flex items-center gap-4 border-t border-border px-4 py-2 text-2xs text-muted-foreground">
					<span className="inline-flex items-center gap-1">
						<kbd className="palette-kbd">↑</kbd>
						<kbd className="palette-kbd">↓</kbd>
						选择
					</span>
					<span className="inline-flex items-center gap-1">
						<kbd className="palette-kbd">Enter</kbd>
						执行
					</span>
					<span className="inline-flex items-center gap-1">
						<kbd className="palette-kbd">Esc</kbd>
						关闭
					</span>
					<span className="ml-auto tabular-nums" aria-live="polite">
						{ranked.length} 项
					</span>
				</div>
			</div>
		</div>
	);
}

function rowClass(selected: boolean, disabled: boolean): string {
	return `palette-row flex h-9 w-full items-center gap-3 rounded-lg px-2.5 text-left ${
		selected ? "palette-row-selected" : ""
	} ${disabled ? "cursor-not-allowed opacity-55" : ""}`;
}
