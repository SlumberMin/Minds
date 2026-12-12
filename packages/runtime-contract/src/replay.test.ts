import { describe, expect, it } from "vitest";
import crash from "../fixtures/crash-recovery.json";
import demo from "../fixtures/demo-conversation.json";
import type { HostCommand, RuntimeEvent, SessionRef } from "./domain";
import { normaliseEvents } from "./normalize";
import { createReplayPort } from "./replay";
import { parseEventScript } from "./script-parse";

const instantDelay = (): Promise<void> => Promise.resolve();

const DEMO_SESSION: SessionRef = { sessionId: "s", cwd: "/tmp", title: null };

async function collect(
	handle: Awaited<ReturnType<ReturnType<typeof createReplayPort>["open"]>>,
	commands: readonly HostCommand[],
): Promise<RuntimeEvent[]> {
	const events: RuntimeEvent[] = [];
	const consumer = (async () => {
		for await (const batch of handle.events()) {
			events.push(...batch.events);
			await handle.ack(batch.seq);
		}
	})();
	for (const command of commands) {
		await handle.submit(command);
	}
	await consumer;
	return events;
}

describe("ReplayRuntimePort", () => {
	it("lists runtimes deduplicated by id", async () => {
		const port = createReplayPort([parseEventScript(demo), parseEventScript(demo)], {
			delay: instantDelay,
		});
		const runtimes = await port.listRuntimes();
		expect(runtimes).toHaveLength(1);
		expect(runtimes[0]?.id).toBe("synthetic:demo");
	});

	it("rejects unknown runtime ids", async () => {
		const port = createReplayPort([parseEventScript(demo)], { delay: instantDelay });
		await expect(port.open(DEMO_SESSION, "nope")).rejects.toThrow(/Unknown runtime/);
	});

	it("replays the demo script in order, waiting on prompts and answers", async () => {
		const port = createReplayPort([parseEventScript(demo)], { delay: instantDelay });
		const handle = await port.open(DEMO_SESSION, "synthetic:demo");

		const events = await collect(handle, [
			{ kind: "prompt", text: "看看仓库状态", images: [] },
			{
				kind: "answer-ui",
				answer: { kind: "choice", requestId: "req-approval-1", value: "allow-once" },
			},
		]);

		expect(events.map((event) => event.type)).toEqual([
			"bound",
			// The demo script announces the command catalog and the model right
			// after binding: the menu and the header are both built from them.
			"commands-available",
			"model-changed",
			"turn-started",
			"message-updated",
			"message-updated",
			"tool-call",
			"ui-requested",
			"tool-call",
			"message-updated",
			"turn-yielded",
			"session-settled",
		]);
	});

	it("normalises to one text patch and renumbers ids", async () => {
		const port = createReplayPort([parseEventScript(demo)], { delay: instantDelay });
		const handle = await port.open(DEMO_SESSION, "synthetic:demo");
		const events = await collect(handle, [
			{ kind: "prompt", text: "go", images: [] },
			{
				kind: "answer-ui",
				answer: { kind: "choice", requestId: "req-approval-1", value: "allow-once" },
			},
		]);

		const normalised = normaliseEvents(events);
		const message = normalised.find((event) => event.type === "message-updated");
		// ids are numbered by first appearance: session=1, turn=2, message=3,
		// tool call=4, ui request=5. Only adjacent deltas merge: the demo
		// script interleaves a tool call and an approval between the first
		// deltas and the completion patch, so the completion stays separate
		// instead of being folded backwards across those events.
		expect(message).toMatchObject({
			type: "message-updated",
			messageId: "id-3",
			patch: {
				appendText: "我先看一下仓库状态。然后我会运行测试。",
				status: "streaming",
			},
		});
		const completion = normalised.filter((event) => event.type === "message-updated").at(-1);
		expect(completion).toMatchObject({
			type: "message-updated",
			messageId: "id-3",
			patch: {
				appendText: "工作区有未提交的改动，测试通过。",
				status: "complete",
			},
		});
		const approval = normalised.find((event) => event.type === "ui-requested");
		expect(approval).toMatchObject({
			type: "ui-requested",
			request: { kind: "approval", requestId: "id-5", callId: "id-4" },
		});
	});

	it("ends the stream with a crash event on the crash script", async () => {
		const port = createReplayPort([parseEventScript(crash)], { delay: instantDelay });
		const handle = await port.open(DEMO_SESSION, "synthetic:crashy");
		const events = await collect(handle, [{ kind: "prompt", text: "go", images: [] }]);
		expect(events.at(-1)).toEqual({ type: "stopped", reason: "crashed" });
	});

	it("stops iterating when the signal aborts", async () => {
		const port = createReplayPort([parseEventScript(demo)], { delay: instantDelay });
		const handle = await port.open(DEMO_SESSION, "synthetic:demo");
		const controller = new AbortController();
		const seen: RuntimeEvent[] = [];

		const consumer = (async () => {
			for await (const batch of handle.events(controller.signal)) {
				seen.push(...batch.events);
				if (seen.length === 1) controller.abort();
			}
		})();

		await consumer;
		// What matters is that the stream stopped: the batch boundary is the
		// transport's business, so asserting an exact prefix would fail whenever
		// the script grows an event that shares a batch with `bound`.
		expect(seen[0]?.type).toBe("bound");
		expect(seen.length).toBeLessThan(4);
	});
});

describe("reopen", () => {
	it("namespaces ids so a reopened script does not collide with the transcript", async () => {
		const port = createReplayPort([parseEventScript(demo)], { delay: instantDelay });
		const commands: HostCommand[] = [
			{ kind: "prompt", text: "go", images: [] },
			{
				kind: "answer-ui",
				answer: { kind: "choice", requestId: "req-approval-1", value: "allow-once" },
			},
		];
		const first = await collect(await port.open(DEMO_SESSION, "synthetic:demo"), commands);
		const second = await collect(await port.open(DEMO_SESSION, "synthetic:demo"), commands);

		const firstMessage = first.find((event) => event.type === "message-updated");
		const secondMessage = second.find((event) => event.type === "message-updated");
		expect(firstMessage).toBeDefined();
		expect(secondMessage).toBeDefined();
		if (firstMessage?.type === "message-updated" && secondMessage?.type === "message-updated") {
			expect(firstMessage.messageId).not.toBe(secondMessage.messageId);
		}
	});
});

describe("namespaced answers", () => {
	it("still accepts an answer addressed to the script's raw request id", async () => {
		const port = createReplayPort([parseEventScript(demo)], { delay: instantDelay });
		const handle = await port.open(DEMO_SESSION, "synthetic:demo");

		const types: string[] = [];
		const consumer = (async () => {
			for await (const batch of handle.events()) {
				types.push(...batch.events.map((event) => event.type));
				await handle.ack(batch.seq);
			}
		})();

		await handle.submit({ kind: "prompt", text: "go", images: [] });
		await handle.submit({
			kind: "answer-ui",
			answer: { kind: "choice", requestId: "req-approval-1", value: "allow-once" },
		});
		await consumer;

		// Reaching the end proves the answer unblocked the `expect` step.
		expect(types.at(-1)).toBe("session-settled");
	});
});
