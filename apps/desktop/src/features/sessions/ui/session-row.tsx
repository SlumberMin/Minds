import { GitBranch, Pencil, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
	deleteSession,
	renameSession,
	type SearchHit,
	type SessionSummaryDto,
} from "../../../bridge";
import { useContextMenu } from "../../../components/context-menu";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { formatSessionTime } from "../model/session-list-store";
import { relativeTime } from "./relative-time";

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
	hits?: readonly SearchHit[];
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
	hits,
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
			if (!(await useConversationStore.getState().stopSession(session.id))) {
				throw new Error("对话尚未停止，请先重试停止。");
			}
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
			<li className="px-2 py-1">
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
		<li className="group relative">
			{menu.element}
			<button
				type="button"
				aria-current={active ? "true" : undefined}
				title={[session.title, session.cwd, `${session.entryCount} 条消息`]
					.filter(Boolean)
					.join("\n")}
				data-active={active ? "true" : undefined}
				className="session-row minds-pressable block w-full rounded-md py-1.5 pr-2 pl-7 text-left"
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
				<span className="session-row-heading flex min-h-5 items-center gap-1.5">
					<span
						className={`min-w-0 flex-1 truncate text-sm ${active ? "font-medium text-foreground" : ""}`}
					>
						{session.title.trim() || "未命名对话"}
					</span>
					<time
						dateTime={session.timestamp}
						title={formatSessionTime(session.timestamp)}
						className="session-row-time max-w-20 truncate text-2xs text-muted-foreground tabular-nums"
					>
						{relativeTime(session.timestamp) ?? formatSessionTime(session.timestamp)}
					</time>
					<span className="sr-only">{session.entryCount} 条消息</span>
				</span>
				{session.degraded && (
					<span
						className="block text-2xs text-destructive"
						title={`${session.malformedLines} 行无法读取`}
					>
						部分记录无法读取
					</span>
				)}
				{liveLabel && (
					<span className="session-row-live flex items-center gap-1.5 text-2xs">{liveLabel}</span>
				)}
				{hits?.[0] && <Excerpt hit={hits[0]} />}
			</button>

			<div className="session-row-actions absolute top-1 right-1 flex gap-0.5">
				<button
					type="button"
					aria-label={`重命名「${session.title}」`}
					title="重命名"
					className="minds-pressable flex size-6 items-center justify-center rounded-md text-muted-foreground hover:bg-background hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={startRename}
				>
					<Pencil size={14} strokeWidth={1.5} aria-hidden="true" />
				</button>
				<button
					type="button"
					aria-label={`查看「${session.title}」的分支`}
					title="查看分支"
					className="minds-pressable flex size-6 items-center justify-center rounded-md text-muted-foreground hover:bg-background hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={onShowBranches}
				>
					<GitBranch size={14} strokeWidth={1.5} aria-hidden="true" />
				</button>
				<button
					type="button"
					aria-label={confirmDelete ? `确认删除「${session.title}」` : `删除「${session.title}」`}
					title={confirmDelete ? "再次点击确认删除" : "删除"}
					className={`minds-pressable flex size-6 items-center justify-center rounded-md hover:bg-background focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none ${confirmDelete ? "text-destructive hover:text-destructive" : "text-muted-foreground hover:text-destructive"}`}
					onClick={() => void handleDelete()}
				>
					<Trash2 size={14} strokeWidth={1.5} aria-hidden="true" />
				</button>
			</div>
			{error && (
				<p role="alert" className="px-2 pb-1 text-2xs wrap-anywhere text-destructive">
					{error}
				</p>
			)}
			{hits && hits.length > 1 && (
				<details className="pb-1 pl-7 text-2xs text-muted-foreground">
					<summary className="cursor-pointer rounded-sm hover:text-foreground focus-visible:outline-ring">
						另有 {hits.length - 1} 条匹配消息
					</summary>
					{hits.slice(1).map((hit) => (
						<button
							key={hit.entryId || hit.timestamp + hit.excerpt}
							type="button"
							onClick={onOpen}
							className="minds-pressable block w-full rounded-md py-1 pr-2 text-left hover:bg-sidebar-accent focus-visible:outline-ring"
						>
							<Excerpt hit={hit} />
						</button>
					))}
				</details>
			)}
		</li>
	);
}

function Excerpt({ hit }: { hit: SearchHit }) {
	return (
		<span className="mt-0.5 line-clamp-2 text-2xs wrap-anywhere text-muted-foreground">
			{hit.role === "user" ? "你" : "AI"} {hit.timestamp?.slice(0, 10)} · {hit.excerpt}
		</span>
	);
}
