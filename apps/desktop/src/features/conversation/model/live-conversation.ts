import type {
	ImageRef,
	RuntimeEvent,
	RuntimeHandle,
	SessionRef,
	UiAnswer,
} from "@minds/runtime-contract";
import { expressionAnswered, feedExpression } from "../../expression/model/expression.store";
import { armConnectWatchdog, phaseFromSnapshot } from "./connect-watchdog";
import {
	type ConversationState,
	initialConversationState,
	reduceConversation,
	removeRequest,
} from "./conversation-state";
import { SessionConnection } from "./session-connection";
import { consumeBatches, readOfflineTranscript } from "./session-stream";
import { finishStreaming } from "./turn-lifecycle";

export function canAbort(state: ConversationState): boolean {
	return state.phase === "streaming" || state.phase === "awaiting-input";
}

export function messageOf(error: unknown): string {
	return error instanceof Error ? error.message : String(error);
}

/** One lifetime per handle. Changing the selected view never replaces the event consumer. */
export class LiveConversation {
	readonly owner: SessionConnection;
	state: ConversationState;
	closing: "stop" | "reconnect" | null = null;
	closeError: string | null = null;
	private watchdog?: () => void;

	private messageSeq = 0;

	constructor(
		readonly session: SessionRef,
		readonly runtimeId: string,
		private readonly active: () => boolean,
		private readonly publish: () => void,
		previous?: ConversationState,
	) {
		this.owner = new SessionConnection(session, runtimeId);
		this.state = {
			...(previous ?? initialConversationState),
			sessionTitle: previous?.sessionTitle ?? session.title,
			cwd: session.cwd,
			pendingRequests: [],
			subagents: [],
			currentTurnId: null,
			phase: "opening",
			stopReason: null,
			error: null,
		};
	}

	get alive(): boolean {
		return !this.closing && !this.owner.controller.signal.aborted;
	}

	update(patch: Partial<ConversationState>): void {
		this.state = { ...this.state, ...patch };
		if (this.state.phase !== "opening") this.watchdog?.();
		this.publish();
	}

	private apply(event: RuntimeEvent): void {
		if (!this.alive) return;
		const before = this.state;
		let next = reduceConversation(before, event, Date.now());
		if (
			event.type === "notice" &&
			event.notice.level === "error" &&
			before.phase === "streaming" &&
			before.currentTurnId === null &&
			before.messages.at(-1)?.role === "user"
		) {
			next = { ...next, phase: "settled", lastTurnStatus: "failed" };
		}
		if (event.type === "bound") {
			next = {
				...next,
				cwd: event.session.cwd ?? before.cwd,
				sessionTitle: event.session.title ?? before.sessionTitle,
			};
		}
		this.update(next);
		if (this.active()) feedExpression(event, this.session.sessionId);
	}

	private fail(error: unknown): void {
		if (!this.alive) return;
		this.update({
			phase: "failed",
			error: messageOf(error),
			pendingRequests: [],
			messages: finishStreaming(this.state.messages, null, true),
			currentTurnId: null,
		});
	}

	async refresh(branchChanged = false): Promise<void> {
		const revision = ++this.owner.revision;
		const transcript = await this.owner.whileActive(
			readOfflineTranscript(this.session.sessionId, branchChanged),
		);
		if (this.alive && revision === this.owner.revision && transcript) this.update(transcript);
	}

	start(takeover: boolean, resume = false): Promise<void> {
		const { owner } = this;
		this.watchdog = armConnectWatchdog(
			this.session,
			() => this.alive && this.state.phase === "opening",
			(snapshot) => {
				if (owner.handle && snapshot?.status === "ready") {
					this.update({
						phase: "ready",
						cwd: snapshot.cwd ?? this.state.cwd,
						sessionTitle: snapshot.title ?? this.state.sessionTitle,
						model: snapshot.model ?? this.state.model,
					});
					return;
				}
				this.fail("无法确认会话连接，请重新打开会话。");
				void this.close().catch(() => undefined);
			},
		);
		const paint = resume
			? Promise.resolve(null)
			: owner.whileActive(readOfflineTranscript(this.session.sessionId));
		owner.painted = paint.then((transcript) => {
			if (!this.alive) return;

			if (transcript) this.update(transcript);
			void this.open(takeover);
		});
		return owner.painted;
	}

	private install(handle: RuntimeHandle, attached: boolean): void {
		const { snapshot } = handle;
		const phase = snapshot ? phaseFromSnapshot(snapshot) : attached ? "ready" : "opening";
		this.update({
			cwd: snapshot?.cwd ?? this.state.cwd,
			sessionTitle: snapshot?.title ?? this.state.sessionTitle,
			model: snapshot?.model ?? this.state.model,
			phase,
			error: phase === "failed" ? "这个会话已经停止，重新打开试试。" : null,
		});
		void consumeBatches(
			handle,
			this.owner.controller,
			() => this.alive,
			(event) => this.apply(event),
			() => {
				if (this.alive && this.state.phase !== "failed") this.fail("连接已中断，请重新打开对话。");
			},
			() => this.refresh(),
		).catch((error: unknown) => this.fail(error));
	}

	private open(takeover: boolean): Promise<RuntimeHandle | null> {
		const { owner } = this;
		if (!this.alive || this.state.phase === "failed") return Promise.resolve(null);
		if (owner.handle) return Promise.resolve(owner.handle);
		if (owner.opening) return owner.opening;
		const work = owner.acquire(takeover, (handle, attached) => this.install(handle, attached));
		owner.opening = owner
			.whileActive(work)
			.catch((error: unknown) => {
				this.fail(error);
				return null;
			})
			.finally(() => {
				owner.opening = null;
			});
		return owner.opening;
	}

	async send(text: string, images: ImageRef[]): Promise<void> {
		if (!this.active() || !this.alive) return;
		let handle = this.owner.handle;
		if (!handle) {
			await this.owner.painted;
			handle = await this.open(false);
		}
		if (!handle || !this.alive || this.state.phase === "failed" || canAbort(this.state)) return;
		this.owner.revision++;
		this.update({ lastPrompt: { text, images }, modelAccessDenied: false });
		this.apply({
			type: "message-updated",
			messageId: `local-${Date.now()}-${++this.messageSeq}`,
			role: "user",
			patch: { appendText: text, status: "complete" },
		});
		if (!this.alive) return;
		if (
			!text.trimStart().startsWith("/") &&
			(this.state.phase === "ready" || this.state.phase === "settled")
		) {
			this.update({ phase: "streaming", lastTurnStatus: null });
		}
		if (!this.alive) return;
		try {
			await handle.submit({ kind: "prompt", text, images });
		} catch (error) {
			this.fail(error);
		}
	}

	async abort(): Promise<void> {
		if (!this.active() || !this.alive) return;
		try {
			await this.owner.handle?.submit({ kind: "abort" });
		} catch (error) {
			if (canAbort(this.state))
				this.apply({
					type: "notice",
					notice: {
						level: "error",
						message: `停止请求没有送达，请重试。${messageOf(error)}`,
						code: "stop.failed",
					},
				});
		}
	}

	async answer(answer: UiAnswer): Promise<void> {
		if (!this.active() || !this.alive || !this.owner.handle)
			throw new Error("会话已结束，无法提交回答。");
		await this.owner.handle.submit({ kind: "answer-ui", answer });
		if (!this.alive) return;
		this.update(removeRequest(this.state, answer.requestId));
		if (this.active()) expressionAnswered();
	}

	close(waitForOpen = true): Promise<void> {
		this.watchdog?.();
		return this.owner.close(waitForOpen);
	}
}
