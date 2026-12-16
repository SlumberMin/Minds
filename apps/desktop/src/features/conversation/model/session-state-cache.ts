import type { LiveConversation } from "./live-conversation";

export const MAX_OPEN_SESSIONS = 6;

export interface SessionStatus {
	id: string;
	title: string;
	label: string;
	working: boolean;
	closing: boolean;
	error: string | null;
}

export function sessionStatus(item: LiveConversation): SessionStatus {
	const { sessionId: id } = item.session;
	const { phase, lastTurnStatus, sessionTitle, pendingRequests, messages } = item.state;
	const waiting = pendingRequests.length > 0;
	const working = waiting || phase === "streaming" || phase === "awaiting-input";
	const label =
		item.closing === "stop"
			? "停止中"
			: item.closeError
				? "停止失败"
				: phase === "opening"
					? "连接中"
					: phase === "failed"
						? "失败"
						: waiting
							? "等待答复"
							: working
								? "运行中"
								: lastTurnStatus === "failed"
									? "本轮失败"
									: "空闲";
	const title =
		sessionTitle?.trim() ||
		messages
			.find((message) => message.role === "user")
			?.text.trim()
			.slice(0, 40) ||
		`新对话 · ${id.slice(0, 6)}`;
	return { id, title, label, working, closing: !!item.closing, error: item.closeError };
}

/** Keep the sidebar snapshot stable while only the text stream changes. */
export function updateStatuses(
	previous: SessionStatus[],
	items: Iterable<LiveConversation>,
): SessionStatus[] {
	const next = Array.from(items, sessionStatus);
	return next.length === previous.length &&
		next.every((item, index) => {
			const old = previous[index];
			return (
				old &&
				old.id === item.id &&
				old.title === item.title &&
				old.label === item.label &&
				old.closing === item.closing &&
				old.error === item.error &&
				old.working === item.working
			);
		})
		? previous
		: next;
}
