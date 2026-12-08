import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listSessions, type SessionSummaryDto } from "../../../bridge";
import { hideCurrentWindow, sendOverlayAction } from "../../../bridge/window";
import { scoreMatch } from "../../palette/model/fuzzy";
import { cwdLabel, formatSessionTime } from "../../sessions/model/session-list-store";
import "./glass-overlay.css";

/** How many rows the panel shows at once. */
const MAX_ROWS = 8;

/**
 * The glass overlay: the interaction layer, floating above the desktop.
 *
 * Under this DOM is the native surface — the real desktop, refracted and
 * dispersed — so the panel itself stays translucent and only its content
 * carries weight. Everything the user can act on lives here: a search field,
 * the recent conversations, and the one action that starts a new one.
 *
 * It is a separate window with its own renderer, so it cannot reach the
 * shell's stores. It sends intents and the shell does the work; that keeps
 * one owner for the session list.
 */
export function GlassOverlay() {
	const [query, setQuery] = useState("");
	const [sessions, setSessions] = useState<SessionSummaryDto[]>([]);
	const [phase, setPhase] = useState<"loading" | "ready" | "error">("loading");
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

	// The panel exists because the user asked for it, so the field takes the
	// keyboard straight away — a search panel that cannot be typed into is
	// just a list.
	useEffect(() => {
		inputRef.current?.focus();
	}, []);

	const rows = useMemo(() => match(sessions, query).slice(0, MAX_ROWS), [sessions, query]);

	// The cursor points at a row; when the list changes under it, it has to
	// point at something that exists.
	useEffect(() => {
		setCursor((current) => (current < rows.length ? current : 0));
	}, [rows.length]);

	const open = useCallback((session: SessionSummaryDto) => {
		void sendOverlayAction({
			kind: "open-session",
			sessionId: session.id,
			cwd: session.cwd,
			title: session.title,
		});
		void hideCurrentWindow();
	}, []);

	const startNew = useCallback(() => {
		void sendOverlayAction({ kind: "new-session" });
		void hideCurrentWindow();
	}, []);

	const onKeyDown = useCallback(
		(event: React.KeyboardEvent<HTMLInputElement>) => {
			if (event.key === "Escape") {
				event.preventDefault();
				void hideCurrentWindow();
				return;
			}
			if (event.key === "ArrowDown") {
				event.preventDefault();
				setCursor((current) => (rows.length ? (current + 1) % rows.length : 0));
				return;
			}
			if (event.key === "ArrowUp") {
				event.preventDefault();
				setCursor((current) => (rows.length ? (current - 1 + rows.length) % rows.length : 0));
				return;
			}
			if (event.key === "Enter") {
				event.preventDefault();
				const session = rows[cursor];
				if (session) open(session);
			}
		},
		[cursor, open, rows],
	);

	return (
		<div className="glass-overlay">
			<div className="glass-overlay__search">
				<input
					ref={inputRef}
					type="search"
					value={query}
					placeholder="搜索对话…"
					aria-label="搜索对话"
					className="glass-overlay__input"
					onChange={(event) => {
						setQuery(event.target.value);
						setCursor(0);
					}}
					onKeyDown={onKeyDown}
				/>
			</div>

			<div className="glass-overlay__body">
				{phase === "loading" && <p className="glass-overlay__hint">正在读取对话记录…</p>}
				{phase === "error" && (
					<p className="glass-overlay__hint glass-overlay__hint--error" role="alert">
						对话记录读取失败。
					</p>
				)}
				{phase === "ready" && rows.length === 0 && (
					<p className="glass-overlay__hint">
						{query ? "没有匹配的对话。" : "还没有对话。发出第一条消息后会出现在这里。"}
					</p>
				)}
				{rows.length > 0 && (
					<ul className="glass-overlay__list" aria-label="最近的对话">
						{rows.map((session, index) => (
							<li key={session.id}>
								<button
									type="button"
									className={
										index === cursor
											? "glass-overlay__row glass-overlay__row--active"
											: "glass-overlay__row"
									}
									onMouseEnter={() => setCursor(index)}
									onClick={() => open(session)}
								>
									<span className="glass-overlay__title">{session.title}</span>
									<span className="glass-overlay__meta">
										<span className="glass-overlay__cwd">{cwdLabel(session.cwd)}</span>
										<span aria-hidden="true">·</span>
										<span>{formatSessionTime(session.timestamp)}</span>
									</span>
								</button>
							</li>
						))}
					</ul>
				)}
			</div>

			<div className="glass-overlay__footer">
				<button type="button" className="glass-overlay__action" onClick={startNew}>
					新建对话
				</button>
				<span className="glass-overlay__hint">Esc 关闭</span>
			</div>
		</div>
	);
}

/**
 * The rows to show.
 *
 * An empty query shows the most recent conversations; a query fuzzy-matches
 * the title, so "jj" finds a Chinese title through its pinyin initials.
 */
function match(sessions: SessionSummaryDto[], query: string): SessionSummaryDto[] {
	const needle = query.trim().toLowerCase();
	if (!needle) {
		return [...sessions].sort((left, right) => right.timestamp.localeCompare(left.timestamp));
	}
	const scored: { session: SessionSummaryDto; score: number }[] = [];
	for (const session of sessions) {
		const score = scoreMatch(session.title.toLowerCase(), needle);
		if (score !== null) scored.push({ session, score });
	}
	scored.sort((left, right) => right.score - left.score);
	return scored.map((entry) => entry.session);
}
