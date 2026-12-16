import type { ImageRef, SessionModel, SessionRef, UiAnswer } from "@minds/runtime-contract";
import { create } from "zustand";
import { resetExpression } from "../../expression/model/expression.store";
import { useCapabilityStore } from "./capability-store";
import { type ConversationState, initialConversationState } from "./conversation-state";
import { LiveConversation, messageOf } from "./live-conversation";
import { sessionIdle } from "./session-idle";
import { MAX_OPEN_SESSIONS, type SessionStatus, updateStatuses } from "./session-state-cache";
import { resolveOpenSessions } from "./session-stream";

export { canAbort } from "./live-conversation";

interface SessionActions {
	retry: () => Promise<void>;
	refreshHistory: () => Promise<void>;
	reconnect: () => boolean;
	send: (text: string, images?: ImageRef[]) => Promise<void>;
	abort: () => Promise<void>;
	answer: (answer: UiAnswer) => Promise<void>;
	confirmModel: (model: SessionModel) => void;
}

interface ConversationStore extends ConversationState, SessionActions {
	workspaceId: string | null;
	sessionId: string | null;
	sessions: SessionStatus[];
	sessionNotice: string | null;
	open: (session: SessionRef, runtimeId: string) => Promise<void>;
	switchTo: (session: SessionRef, runtimeId: string) => Promise<void>;
	focusSession: (id: string) => void;
	recoverExisting: () => Promise<boolean>;
	stopSession: (id: string) => Promise<boolean>;
	close: () => Promise<void>;
}

const disconnected: SessionActions = {
	retry: async () => {},
	refreshHistory: async () => {},
	reconnect: () => false,
	send: async () => {},
	abort: async () => {},
	answer: async () => {
		throw new Error("会话已结束，无法提交回答。");
	},
	confirmModel: () => {},
};

/** Only the foreground view is projected. Owners and callbacks survive every batch and tab switch. */
export const useConversationStore = create<ConversationStore>()((set, get) => {
	const live = new Map<string, LiveConversation>();
	const actions = new WeakMap<LiveConversation, SessionActions>();
	let active: LiveConversation | null = null;
	let recovery: Promise<boolean> | null = null;

	function publish(source: LiveConversation | null) {
		const sessions = updateStatuses(get().sessions, live.values());
		if (source !== active) {
			if (sessions !== get().sessions) set({ sessions });
			return;
		}
		const capabilities = active?.owner.handle?.descriptor.capabilities ?? null;
		const available = useCapabilityStore.getState();
		if (available.capabilities !== capabilities) available.setCapabilities(capabilities);
		set({
			...(active?.state ?? initialConversationState),
			...(active ? actions.get(active) : disconnected),
			sessionId: active?.session.sessionId ?? null,
			workspaceId: active?.session.workspaceId ?? null,
			sessions,
		});
	}

	function focus(item: LiveConversation | null) {
		if (active !== item) {
			if (active) active.owner.revision++;
			active = item;
			resetExpression();
		}
		publish(item);
	}

	function createEntry(session: SessionRef, runtimeId: string, previous?: ConversationState) {
		const item: LiveConversation = new LiveConversation(
			session,
			runtimeId,
			() => item === active,
			() => publish(item),
			previous,
		);
		live.set(session.sessionId, item);
		actions.set(item, {
			reconnect: () => {
				if (item !== active || !item.alive || !sessionIdle(item.state)) return false;
				void reopen(item);
				return true;
			},
			retry: async () => {
				if (item === active && item.state.phase === "failed" && !item.closing) await reopen(item);
			},
			refreshHistory: async () => {
				if (item === active && item.alive) await item.refresh(true);
			},
			send: (text, images = []) => item.send(text, images),
			abort: () => item.abort(),
			answer: (answer) => item.answer(answer),
			confirmModel: (model) => {
				if (item === active && item.alive) item.update({ model });
			},
		});
		return item;
	}

	async function release(item: LiveConversation, reason: "stop" | "reconnect"): Promise<boolean> {
		item.closing = reason;
		item.closeError = null;
		item.update({ phase: "opening", error: null });
		let timeout: ReturnType<typeof setTimeout> | undefined;
		try {
			await Promise.race([
				item.close(),
				new Promise<never>((_, reject) => {
					timeout = setTimeout(() => reject(new Error("等待会话停止超时，请重试。")), 12_000);
				}),
			]);
			return live.get(item.session.sessionId) === item;
		} catch (error) {
			if (live.get(item.session.sessionId) !== item) return false;
			item.closing = null;
			item.closeError = messageOf(error);
			item.update({ phase: "failed", error: item.closeError });
			return false;
		} finally {
			clearTimeout(timeout);
		}
	}

	async function reopen(item: LiveConversation) {
		const session = { ...item.session, cwd: item.state.cwd ?? item.session.cwd };
		const model = get().model ?? item.state.model;
		if (model) session.resumeModel = model;
		if (!(await release(item, "reconnect"))) return;
		if (active !== item) {
			live.delete(session.sessionId);
			publish(item);
			return;
		}
		const next = createEntry(session, item.runtimeId, item.state);
		focus(next);
		await next.start(false, true);
	}

	async function stopSession(id: string): Promise<boolean> {
		const item = live.get(id);
		if (!item) return true;
		if (item.closing) return false;
		const title = get().sessions.find((s) => s.id === id)?.title ?? "对话";
		if (!(await release(item, "stop"))) return false;
		live.delete(id);
		if (active === item) focus(Array.from(live.values()).at(-1) ?? null);
		else publish(item);
		set({ sessionNotice: `已停止「${title}」并关闭连接。` });
		return true;
	}

	const focusSession = (id: string) => {
		const item = live.get(id);
		if (!item) return;
		set({ sessionNotice: null });
		focus(item);
	};

	async function select(ref: SessionRef, runtimeId: string) {
		const existing = live.get(ref.sessionId);
		if (existing) {
			focusSession(ref.sessionId);
			return;
		}
		if (live.size >= MAX_OPEN_SESSIONS) {
			set({ sessionNotice: `最多同时打开 ${MAX_OPEN_SESSIONS} 个对话。请先在侧栏关闭一个。` });
			return;
		}
		const item = createEntry(
			ref.cwd !== null && !ref.cwd.trim() ? { ...ref, cwd: null } : ref,
			runtimeId,
		);
		set({ sessionNotice: null });
		focus(item);
		await item.start(false);
	}

	function recoverExisting(): Promise<boolean> {
		if (active) return Promise.resolve(true);
		if (recovery) return recovery;
		const lookup: Promise<boolean> = resolveOpenSessions()
			.then(async (sessions) => {
				if (recovery !== lookup || active) return true;
				if (!sessions.length) return false;
				const entries = sessions.map((ref) => createEntry(ref, "omp"));
				focus(entries[0] ?? null);
				await Promise.all(entries.map((entry) => entry.start(true)));
				return true;
			})
			.finally(() => {
				if (recovery === lookup) recovery = null;
			});
		recovery = lookup;
		return lookup;
	}

	return {
		...initialConversationState,
		...disconnected,
		sessionId: null,
		workspaceId: null,
		sessions: [],
		sessionNotice: null,
		open: select,
		switchTo: select,
		focusSession,
		recoverExisting,
		stopSession,
		// Full teardown is reserved for the window lifecycle and test fixtures.
		close: async () => {
			const entries = [...live.values()];
			live.clear();
			recovery = null;
			focus(null);
			set({ sessionNotice: null });
			await Promise.allSettled(entries.map((item) => item.close(false)));
		},
	};
});
