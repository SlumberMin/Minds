import { GitBranch, Pencil, Trash2 } from "lucide-react";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { deleteSession, renameSession, type SessionSummaryDto } from "../../../bridge";
import { useContextMenu } from "../../../components/context-menu";
import { cwdLabel, formatSessionTime } from "../model/session-list-store";

interface SessionRowProps {
	session: SessionSummaryDto;
	active: boolean;
	/** Real phase of the open session. Only the open row may carry one. */
	liveLabel: string | null;
	onOpen: () => void;
	/** Called after a rename was accepted, so the list can re-read the index. */
	onRenamed: () => void;
	/** Opens this session's branch structure. */
	onShowBranches: () => void;
	/** Called after the session was deleted, so the list can re-read the index. */
	onDeleted: () => void;
	/** Position in the entrance stagger; capped by the caller's list. */
	staggerIndex?: number;
}

function staggerStyle(index: number): CSSProperties {
	return { "--stagger-index": index } as CSSProperties;
}

/**
 * One session in the sidebar.
 *
 * The row is a button; its actions appear on hover or keyboard focus only, so
 * the list stays a list of conversations rather than a wall of icons. Rename
 * happens in place: a modal for a one-field edit would cost more than it saves.
 */
export function SessionRow({
	session,
	active,
	liveLabel,
	onOpen,
	onRenamed,
	onShowBranches,
	onDeleted,
	staggerIndex = 0,
}: SessionRowProps) {
	const [editing, setEditing] = useState(false);
	const [draft, setDraft] = useState(session.title);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	const [confirmDelete, setConfirmDelete] = useState(false);
	const inputRef = useRef<HTMLInputElement | null>(null);
	const menu = useContextMenu();
	const startRename = (): void => {
		setDraft(session.title);
		setError(null);
		setEditing(true);
	};
	const handleDelete = async (): Promise<void> => {
		if (!confirmDelete) {
			setConfirmDelete(true);
			return;
		}
		setBusy(true);
		setError(null);
		try {
			await deleteSession(session.id);
			onDeleted();
		} catch (failure) {
			setError(failure instanceof Error ? failure.message : String(failure));
			setConfirmDelete(false);
		} finally {
			setBusy(false);
		}
	};

	// A confirm that was armed but never completed should not linger armed
	// forever: the next click on the trash can would delete without warning.
	useEffect(() => {
		if (!confirmDelete) return;
		const timer = window.setTimeout(() => setConfirmDelete(false), 4000);
		return () => window.clearTimeout(timer);
	}, [confirmDelete]);

	useEffect(() => {
		if (editing) inputRef.current?.select();
	}, [editing]);

	const commit = async (): Promise<void> => {
		const name = draft.trim();
		if (name.length === 0 || name === session.title) {
			setEditing(false);
			setDraft(session.title);
			return;
		}
		setBusy(true);
		setError(null);
		try {
			await renameSession(session.id, name);
			setEditing(false);
			onRenamed();
		} catch (failure) {
			// The old title is still what the file holds, so the row keeps the
			// draft on screen with the reason instead of silently reverting.
			setError(failure instanceof Error ? failure.message : String(failure));
		} finally {
			setBusy(false);
		}
	};

	if (editing) {
		return (
			<li className="minds-enter px-2 py-1.5" style={staggerStyle(staggerIndex)}>
				<label className="sr-only" htmlFor={`rename-${session.id}`}>
					重命名对话
				</label>
				<input
					id={`rename-${session.id}`}
					ref={inputRef}
					value={draft}
					disabled={busy}
					className="w-full rounded-md border border-ring bg-background px-2 py-1 text-xs outline-none"
					onChange={(event) => setDraft(event.target.value)}
					onKeyDown={(event) => {
						if (event.key === "Enter") {
							event.preventDefault();
							void commit();
						}
						if (event.key === "Escape") {
							event.preventDefault();
							setEditing(false);
							setDraft(session.title);
							setError(null);
						}
					}}
					onBlur={() => {
						if (!busy) {
							setEditing(false);
							setDraft(session.title);
						}
					}}
				/>
				{error && (
					<p role="alert" className="mt-1 text-2xs text-destructive">
						重命名失败：{error}
					</p>
				)}
			</li>
		);
	}

	return (
		<li className="minds-enter group relative" style={staggerStyle(staggerIndex)}>
			{menu.element}
			{error && (
				<p role="alert" className="px-2 pb-1 text-2xs text-destructive">
					{error}
				</p>
			)}
			<button
				type="button"
				aria-current={active ? "true" : undefined}
				className={
					active
						? "minds-pressable w-full rounded-md border border-border bg-accent px-2 py-1.5 text-left"
						: "minds-pressable w-full rounded-md px-2 py-1.5 text-left hover:bg-accent"
				}
				onClick={onOpen}
				onContextMenu={(event) =>
					menu.openAt(event, [
						{ label: "打开", run: onOpen },
						{ label: "重命名", run: startRename },
						{ label: "查看分支", run: onShowBranches },
						{ label: confirmDelete ? "确认删除" : "删除", run: handleDelete },
					])
				}
			>
				<span className="flex items-baseline gap-1.5 pr-12">
					<span className="truncate text-xs">{session.title}</span>
					{session.degraded && (
						<span
							className="shrink-0 text-2xs text-destructive"
							title={`${session.malformedLines} 行无法解析`}
						>
							部分记录无法读取
						</span>
					)}
				</span>
				<span className="mt-0.5 flex items-center gap-1.5 text-2xs text-muted-foreground">
					<span className="truncate font-mono">{cwdLabel(session.cwd)}</span>
					<span aria-hidden="true">·</span>
					<span className="shrink-0">{session.entryCount} 条对话</span>
					<span aria-hidden="true">·</span>
					<span className="shrink-0">{formatSessionTime(session.timestamp)}</span>
				</span>
				{liveLabel && <span className="mt-0.5 block text-2xs text-foreground">{liveLabel}</span>}
			</button>

			<div className="absolute top-1 right-1 hidden gap-0.5 group-hover:flex group-focus-within:flex">
				<button
					type="button"
					aria-label={`重命名「${session.title}」`}
					title="重命名"
					className="minds-pressable flex size-6 items-center justify-center rounded-md bg-background text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={startRename}
				>
					<Pencil size={13} strokeWidth={1.5} aria-hidden="true" />
				</button>
				<button
					type="button"
					aria-label={`查看「${session.title}」的分支`}
					title="查看分支"
					className="minds-pressable flex size-6 items-center justify-center rounded-md bg-background text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={onShowBranches}
				>
					<GitBranch size={13} strokeWidth={1.5} aria-hidden="true" />
				</button>
				<button
					type="button"
					aria-label={confirmDelete ? `确认删除「${session.title}」` : `删除「${session.title}」`}
					title={confirmDelete ? "再次点击确认删除" : "删除"}
					className={`minds-pressable flex size-6 items-center justify-center rounded-md bg-background focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none ${confirmDelete ? "text-destructive hover:text-destructive" : "text-muted-foreground hover:text-destructive"}`}
					onClick={() => void handleDelete()}
				>
					<Trash2 size={13} strokeWidth={1.5} aria-hidden="true" />
				</button>
			</div>
		</li>
	);
}
