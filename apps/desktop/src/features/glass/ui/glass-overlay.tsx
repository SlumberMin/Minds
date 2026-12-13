import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listSessions, type SessionSummaryDto } from "../../../bridge/session-list";
import { type OverlayCommand, onOverlayState, sendOverlayAction } from "../../../bridge/window";
import { scoreMatch } from "../../palette/model/fuzzy";
import { cwdLabel, formatSessionTime } from "../../sessions/model/session-list-store";
import "./glass-overlay.css";

/** How many rows the panel shows at once. */
const MAX_ROWS = 8;

/** One line the user can act on. */
type Row =
	| { kind: "session"; key: string; score: number; session: SessionSummaryDto }
	| { kind: "command"; key: string; score: number; command: OverlayCommand };

/** The open session's phase, in the user's words. */
function phaseLabel(phase: string | null): string | null {
	if (phase === null) return null;
	if (phase === "streaming") return "运行中";
	if (phase === "awaiting-input") return "等待你处理";
	if (phase === "opening" || phase === "idle") return "正在连接";
	if (phase === "failed") return "已中断";
	return "空闲";
}

/**
 * The glass overlay: the interaction layer, floating above the desktop.
 *
 * Under this DOM is the native surface — the real desktop, refracted and
 * dispersed — so the panel itself stays translucent and only its content
 * carries weight. Everything the user can act on lives here: a search field,
 * the recent conversations, the commands the shell offers, and the one action
 * that starts a new conversation.
 *
 * It is a separate window with its own renderer, so it cannot reach the
 * shell's stores. It sends intents and the shell does the work; that keeps one
 * owner for the session list, the registry and the conversation state.
 */
export function GlassOverlay() {
	const [query, setQuery] = useState("");
	const [sessions, setSessions] = useState<SessionSummaryDto[]>([]);
	const [phase, setPhase] = useState<"loading" | "ready" | "error">("loading");
	const [shellPhase, setShellPhase] = useState<string | null>(null);
	const [shellTitle, setShellTitle] = useState<string | null>(null);
	const [commands, setCommands] = useState<OverlayCommand[]>([]);
	const [cursor, setCursor] = useState(0);
	const inputRef = useRef<HTMLInputElement>(null);

	const load = useCallback(async () => {
		try {
			setSessions(await listSessions());
			setPhase("ready");
		} catch {
			setPhase("error");
		}
	}, []);

	useEffect(() => {
		void load();
	}, [load]);

	// The shell owns the conversation state and the command registry, so the
	// panel asks for them instead of guessing. Asking on mount matters: events
	// published before this window existed were never heard.
	useEffect(() => {
		let unlisten: (() => void) | null = null;
		let disposed = false;
		void onOverlayState((state) => {
			setShellPhase(state.phase);
			setShellTitle(state.title);
			setCommands(state.commands);
		}).then((stop) => {
			if (disposed) {
				stop?.();
				return;
			}
			unlisten = stop;
			void sendOverlayAction({ kind: "sync" });
		});
		return () => {
			disposed = true;
			unlisten?.();
		};
	}, []);

	// The panel exists because the user asked for it, so the field takes the
	// keyboard straight away — a search panel that cannot be typed into is
	// just a list.
	useEffect(() => {
		inputRef.current?.focus();
	}, []);

	const rows = useMemo(
		() => match(sessions, commands, query).slice(0, MAX_ROWS),
		[sessions, commands, query],
	);

	// The cursor points at a row; when the list changes under it, it has to
	// point at something that exists.
	useEffect(() => {
		setCursor((current) => (current < rows.length ? current : 0));
	}, [rows.length]);

	const act = useCallback((row: Row) => {
		if (row.kind === "session") {
			void sendOverlayAction({
				kind: "open-session",
				sessionId: row.session.id,
				cwd: row.session.cwd,
				title: row.session.title,
			});
			return;
		}
		if (row.command.disabled !== null) return;
		void sendOverlayAction({ kind: "run-command", commandId: row.command.id });
	}, []);

	const onKeyDown = useCallback(
		(event: React.KeyboardEvent<HTMLInputElement>) => {
			if (event.key === "Escape") {
				event.preventDefault();
				void sendOverlayAction({ kind: "dismiss" });
				return;
			}
			if (event.key === "ArrowDown") {
				event.preventDefault();
				setCursor((current) => (rows.length ? (current + 1) % rows.length : 0));
				return;
			}
			if (event.key === "ArrowUp") {
				event.preventDefault();
				setCursor((current) => (current - 1 + rows.length) % rows.length);
				return;
			}
			if (event.key === "Enter") {
				event.preventDefault();
				const row = rows[cursor];
				if (row) act(row);
			}
		},
		[act, cursor, rows],
	);

	const status = phaseLabel(shellPhase);

	return (
		<div className="glass-overlay minds-enter">
			<div className="glass-overlay__search">
				<input
					ref={inputRef}
					type="search"
					value={query}
					placeholder="搜索对话或命令…"
					aria-label="搜索对话或命令"
					className="glass-overlay__input"
					onChange={(event) => {
						setQuery(event.target.value);
						setCursor(0);
					}}
					onKeyDown={onKeyDown}
				/>
			</div>

			{status !== null && (
				<p className="glass-overlay__status">
					<span className="glass-overlay__status-dot" aria-hidden="true" />
					<span>{status}</span>
					{shellTitle !== null && <span className="glass-overlay__status-title">{shellTitle}</span>}
				</p>
			)}

			<div className="glass-overlay__body">
				{phase === "loading" && <p className="glass-overlay__hint">正在读取对话记录…</p>}
				{phase === "error" && (
					<p className="glass-overlay__hint glass-overlay__hint--error" role="alert">
						对话记录读取失败。
					</p>
				)}
				{phase === "ready" && rows.length === 0 && (
					<p className="glass-overlay__hint">
						{query ? "没有匹配的内容。" : "还没有对话。发出第一条消息后会出现在这里。"}
					</p>
				)}
				{rows.length > 0 && (
					<ul className="glass-overlay__list" aria-label="对话与命令">
						{rows.map((row, index) => (
							<li key={row.key}>
								<button
									type="button"
									aria-disabled={row.kind === "command" && row.command.disabled !== null}
									className={rowClass(index === cursor, row)}
									onMouseEnter={() => setCursor(index)}
									onClick={() => act(row)}
								>
									<span className="glass-overlay__title">
										{row.kind === "session" ? row.session.title : row.command.title}
									</span>
									<span className="glass-overlay__meta">
										{row.kind === "session" ? (
											<>
												<span className="glass-overlay__cwd">{cwdLabel(row.session.cwd)}</span>
												<span>{formatSessionTime(row.session.timestamp)}</span>
											</>
										) : (
											<>
												<span>{row.command.group}</span>
												{row.command.disabled !== null ? (
													<span>{row.command.disabled}</span>
												) : (
													row.command.shortcut !== null && <kbd>{row.command.shortcut}</kbd>
												)}
											</>
										)}
									</span>
								</button>
							</li>
						))}
					</ul>
				)}
			</div>

			<div className="glass-overlay__footer">
				<button
					type="button"
					className="glass-overlay__action"
					onClick={() => void sendOverlayAction({ kind: "new-session" })}
				>
					新建对话
				</button>
				<span className="glass-overlay__hint">Esc 关闭</span>
			</div>
		</div>
	);
}

function rowClass(active: boolean, row: Row): string {
	const disabled = row.kind === "command" && row.command.disabled !== null;
	return [
		"glass-overlay__row",
		active ? "glass-overlay__row--active" : "",
		disabled ? "glass-overlay__row--disabled" : "",
	]
		.filter((name) => name !== "")
		.join(" ");
}

/**
 * The rows to show.
 *
 * An empty query shows the most recent conversations: the panel is a launcher,
 * and a launcher opens with what you were just doing. A query fuzzy-matches
 * conversation titles *and* the shell's commands, so "jj" finds a Chinese title
 * through its pinyin initials and "new" finds 新建对话.
 */
function match(sessions: SessionSummaryDto[], commands: OverlayCommand[], query: string): Row[] {
	const needle = query.trim().toLowerCase();
	if (!needle) {
		return [...sessions]
			.sort((left, right) => right.timestamp.localeCompare(left.timestamp))
			.map((session) => ({ kind: "session" as const, key: session.id, score: 0, session }));
	}

	const scored: Row[] = [];
	for (const session of sessions) {
		const score = scoreMatch(session.title.toLowerCase(), needle);
		if (score !== null) scored.push({ kind: "session", key: session.id, score, session });
	}
	for (const command of commands) {
		const haystacks = [command.title, command.group, ...command.keywords];
		let best: number | null = null;
		for (const haystack of haystacks) {
			const score = scoreMatch(haystack.toLowerCase(), needle);
			if (score !== null && (best === null || score > best)) best = score;
		}
		if (best !== null) scored.push({ kind: "command", key: command.id, score: best, command });
	}
	scored.sort((left, right) => right.score - left.score);
	return scored;
}
