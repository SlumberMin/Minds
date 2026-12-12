/**
 * In-memory implementation of `RuntimePort` driven by an event script.
 *
 * Used by component tests, the browser preview, and (mirrored in Rust) the
 * synthetic adapter. Delays are injectable so tests can run on a virtual clock;
 * the default respects real time so the browser demo streams believably.
 */
import { AsyncQueue } from "./async-queue";
import type {
	HostCommand,
	RuntimeBatch,
	RuntimeDescriptor,
	RuntimeEvent,
	SessionRef,
} from "./domain";
import type { RuntimeHandle, RuntimePort } from "./port";
import type { EventScript, ExpectMatch } from "./script";
import { matchesCommand, UNKNOWN_EVENT_PAYLOAD } from "./script";

export interface ReplayOptions {
	/** Wait for a `delay` step. Defaults to real time; tests pass an instant one. */
	delay?: (ms: number) => Promise<void>;
}

/** Strip the per-handle namespace suffix, if any. */
function baseId(value: string): string {
	const separator = value.lastIndexOf("#");
	return separator >= 0 ? value.slice(0, separator) : value;
}

/**
 * Compare a matcher against a command, ignoring per-handle id namespaces.
 * Both directions matter: tests submit raw script ids, the UI submits the
 * namespaced ids it received in events.
 */
export function matchesIgnoringNamespace(match: ExpectMatch, command: HostCommand): boolean {
	if (match.kind === "answer-ui" && match.requestId !== null && command.kind === "answer-ui") {
		return baseId(command.answer.requestId) === baseId(match.requestId);
	}
	return matchesCommand(match, command);
}

const realDelay = (ms: number): Promise<void> =>
	new Promise((resolve) => {
		setTimeout(resolve, ms);
	});

interface CommandWaiter {
	match: ExpectMatch;
	resolve: (command: HostCommand | null) => void;
}

class CommandMailbox {
	#buffer: HostCommand[] = [];
	#waiters: CommandWaiter[] = [];
	#closed = false;

	submit(command: HostCommand): void {
		if (this.#closed) return;
		for (let index = 0; index < this.#waiters.length; index += 1) {
			const waiter = this.#waiters[index];
			if (waiter && matchesIgnoringNamespace(waiter.match, command)) {
				this.#waiters.splice(index, 1);
				waiter.resolve(command);
				return;
			}
		}
		this.#buffer.push(command);
	}

	/** Next matching command, waiting for it; `null` when the mailbox closes. */
	nextMatching(match: ExpectMatch): Promise<HostCommand | null> {
		const index = this.#buffer.findIndex((command) => matchesIgnoringNamespace(match, command));
		if (index >= 0) {
			const [command] = this.#buffer.splice(index, 1);
			return Promise.resolve(command ?? null);
		}
		if (this.#closed) return Promise.resolve(null);
		return new Promise((resolve) => {
			this.#waiters.push({ match, resolve });
		});
	}

	close(): void {
		this.#closed = true;
		// Release everyone still waiting with null, as nextMatching promises;
		// dropping them would hang the consumer forever.
		for (const waiter of this.#waiters.splice(0)) {
			waiter.resolve(null);
		}
	}
}

class ReplayHandle implements RuntimeHandle {
	readonly descriptor: RuntimeDescriptor;
	#script: EventScript;
	#delay: (ms: number) => Promise<void>;
	#queue = new AsyncQueue<RuntimeEvent>();
	#mailbox = new CommandMailbox();
	#closed = false;
	#started = false;
	#seq = 0;
	/**
	 * Script ids are namespaced per handle so reopening a session does not
	 * replay into the previous transcript's message / turn / request ids.
	 */
	#suffix = Math.random().toString(36).slice(2, 8);

	constructor(script: EventScript, options: ReplayOptions) {
		this.#script = script;
		this.descriptor = script.runtime;
		this.#delay = options.delay ?? realDelay;
	}

	submit(command: HostCommand): Promise<void> {
		this.#mailbox.submit(command);
		return Promise.resolve();
	}

	events(signal?: AbortSignal): AsyncIterable<RuntimeBatch> {
		return this.#iterate(signal);
	}

	ack(seq: number): Promise<void> {
		// Replay has no backpressure; the ack is part of the port contract so
		// consumers can be written against the production behaviour.
		void this.#seq;
		void seq;
		return Promise.resolve();
	}

	async close(): Promise<void> {
		if (this.#closed) return;
		this.#closed = true;
		this.#mailbox.close();
		this.#queue.end();
	}

	#start(): void {
		if (this.#started) return;
		this.#started = true;
		void this.#run();
	}

	async #run(): Promise<void> {
		for (const step of this.#script.steps) {
			if (this.#closed) return;

			switch (step.kind) {
				case "expect": {
					const command = await this.#mailbox.nextMatching(step.match);
					if (!command) return;
					break;
				}
				case "delay":
					await this.#delay(step.ms);
					break;
				case "emit":
					this.#queue.push(this.#namespace(step.event));
					break;
				case "fault":
					if (step.fault === "crash") {
						this.#queue.push({ type: "stopped", reason: "crashed" });
						this.#queue.end();
						return;
					}
					if (step.fault === "unknown-event") {
						this.#queue.push({
							type: "unknown",
							wireType: "synthetic.unknown",
							payload: UNKNOWN_EVENT_PAYLOAD,
						});
					}
					// `hang`: stall this step until the handle closes.
					if (step.fault === "hang") {
						while (!this.#closed) {
							await this.#delay(50);
						}
						return;
					}
					break;
			}
		}
		// Script exhausted: the runtime is done producing events.
		this.#queue.end();
	}

	/** Rewrite ids so each handle incarnation owns a fresh id space. */
	#namespace(event: RuntimeEvent): RuntimeEvent {
		const id = (value: string): string => `${value}#${this.#suffix}`;
		switch (event.type) {
			case "bound":
				return { ...event, session: { ...event.session, sessionId: id(event.session.sessionId) } };
			case "model-changed":
				return event;
			case "commands-available":
				// Command names are not ids: they are what the user types, so
				// namespacing them would make every command unusable.
				return event;
			case "turn-started":
				return { ...event, turnId: id(event.turnId) };
			case "turn-yielded":
				return { ...event, turnId: id(event.turnId) };
			case "message-updated":
				return { ...event, messageId: id(event.messageId) };
			case "tool-call":
				return { ...event, event: { ...event.event, callId: id(event.event.callId) } };
			case "ui-requested": {
				const request = event.request;
				return {
					...event,
					request:
						request.kind === "approval"
							? {
									...request,
									requestId: id(request.requestId),
									callId: request.callId === null ? null : id(request.callId),
								}
							: { ...request, requestId: id(request.requestId) },
				};
			}
			case "subagent":
				return { ...event, event: { ...event.event, subagentId: id(event.event.subagentId) } };
			case "session-settled":
			case "notice":
			case "stopped":
			case "unknown":
				return event;
		}
	}

	async *#iterate(signal?: AbortSignal): AsyncGenerator<RuntimeBatch> {
		this.#start();
		const onAbort = (): void => {
			void this.close();
		};
		signal?.addEventListener("abort", onAbort, { once: true });
		try {
			// The replay emits one batch per event; the production transport
			// coalesces, but the renderer must not depend on batch size.
			for await (const event of this.#queue) {
				this.#seq += 1;
				yield { seq: this.#seq, events: [event] };
			}
		} finally {
			signal?.removeEventListener("abort", onAbort);
			await this.close();
		}
	}
}

export class ReplayRuntimePort implements RuntimePort {
	#scripts: readonly EventScript[];
	#options: ReplayOptions;

	constructor(scripts: readonly EventScript[], options: ReplayOptions = {}) {
		if (scripts.length === 0) {
			throw new Error("ReplayRuntimePort requires at least one event script");
		}
		this.#scripts = scripts;
		this.#options = options;
	}

	listRuntimes(): Promise<RuntimeDescriptor[]> {
		const seen = new Map<string, RuntimeDescriptor>();
		for (const script of this.#scripts) {
			seen.set(script.runtime.id, script.runtime);
		}
		return Promise.resolve([...seen.values()]);
	}

	open(session: SessionRef, runtimeId: string): Promise<RuntimeHandle> {
		void session;
		const script = this.#scripts.find((candidate) => candidate.runtime.id === runtimeId);
		if (!script) {
			return Promise.reject(new Error(`Unknown runtime: ${runtimeId}`));
		}
		return Promise.resolve(new ReplayHandle(script, this.#options));
	}
}

export function createReplayPort(
	scripts: readonly EventScript[],
	options: ReplayOptions = {},
): RuntimePort {
	return new ReplayRuntimePort(scripts, options);
}
