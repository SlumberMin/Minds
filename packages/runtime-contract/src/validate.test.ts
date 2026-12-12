import { describe, expect, it } from "vitest";
import crash from "../fixtures/crash-recovery.json";
import demo from "../fixtures/demo-conversation.json";
import interactions from "../fixtures/interactions.json";
import {
	ContractViolation,
	parseEventScript,
	parseHostCommand,
	parseRuntimeEvent,
	parseSessionSnapshot,
	parseUiAnswer,
} from "./index";

describe("parseEventScript", () => {
	it("accepts the committed demo fixture", () => {
		const script = parseEventScript(demo);
		expect(script.name).toBe("demo-conversation");
		expect(script.steps[0]?.kind).toBe("emit");
		expect(script.runtime.capabilities.streaming).toBe(true);
	});

	it("accepts the crash fixture with a fault step", () => {
		const script = parseEventScript(crash);
		expect(script.steps.at(-1)).toEqual({ kind: "fault", fault: "crash" });
	});

	it("rejects unknown step kinds with a path", () => {
		const broken = {
			name: "x",
			description: "x",
			runtime: demo.runtime,
			steps: [{ kind: "teleport" }],
		};
		expect(() => parseEventScript(broken)).toThrow(ContractViolation);
		expect(() => parseEventScript(broken)).toThrow(/steps\[0\]\.kind/);
	});

	it("rejects negative delays", () => {
		const broken = {
			name: "x",
			description: "x",
			runtime: demo.runtime,
			steps: [{ kind: "delay", ms: -1 }],
		};
		expect(() => parseEventScript(broken)).toThrow(/non-negative/);
	});

	it("rejects a malformed emitted event", () => {
		const broken = {
			name: "x",
			description: "x",
			runtime: demo.runtime,
			steps: [{ kind: "emit", event: { type: "turn-started" } }],
		};
		expect(() => parseEventScript(broken)).toThrow(/steps\[0\]\.event\.turnId/);
	});
});

describe("parseRuntimeEvent", () => {
	it("keeps tool-call optional fields absent when omitted", () => {
		const event = parseRuntimeEvent({
			type: "tool-call",
			event: { callId: "c1", phase: "started", tool: "shell" },
		});
		expect(event.type).toBe("tool-call");
		if (event.type === "tool-call") {
			expect(event.event).toEqual({ callId: "c1", phase: "started", tool: "shell" });
		}
	});

	it("accepts a requires-action tool-call phase (approval pending)", () => {
		const event = parseRuntimeEvent({
			type: "tool-call",
			event: { callId: "c1", phase: "requires-action", tool: "shell" },
		});
		if (event.type === "tool-call") {
			expect(event.event.phase).toBe("requires-action");
		} else {
			throw new Error("expected tool-call event");
		}
	});

	it("rejects an approval request without a tool name", () => {
		expect(() =>
			parseRuntimeEvent({
				type: "ui-requested",
				request: {
					kind: "approval",
					requestId: "r1",
					title: "Allow tool: shell",
					callId: null,
					choices: [],
					paths: [],
					confidence: "exact",
				},
			}),
		).toThrow(/request\.tool/);
	});

	it("rejects non-finite numbers in payloads", () => {
		expect(() =>
			parseRuntimeEvent({
				type: "unknown",
				wireType: "x",
				payload: { value: Number.POSITIVE_INFINITY },
			}),
		).toThrow(/expected JSON value/);
	});

	it("rejects an unknown event type", () => {
		expect(() => parseRuntimeEvent({ type: "teleport" })).toThrow(/event\.type/);
	});
});

describe("parseHostCommand", () => {
	it("accepts a prompt with images", () => {
		expect(
			parseHostCommand({
				kind: "prompt",
				text: "hi",
				images: [{ source: "data:image/png;base64,AA", mimeType: "image/png" }],
			}),
		).toEqual({
			kind: "prompt",
			text: "hi",
			images: [{ source: "data:image/png;base64,AA", mimeType: "image/png" }],
		});
	});

	it("rejects an answer with a wrong value type", () => {
		expect(() =>
			parseHostCommand({
				kind: "answer-ui",
				answer: { kind: "confirm", requestId: "r1", value: "yes" },
			}),
		).toThrow(/answer\.value/);
	});

	it("accepts form data shaped as HTML submits it", () => {
		const answer = parseUiAnswer({
			kind: "form",
			requestId: "r1",
			data: { version: "0.1.0", count: 3, tags: ["a", "b"] },
		});
		expect(answer).toEqual({
			kind: "form",
			requestId: "r1",
			data: { version: "0.1.0", count: 3, tags: ["a", "b"] },
		});
	});

	it("rejects a form value that is not a string, number or string list", () => {
		expect(() => parseUiAnswer({ kind: "form", requestId: "r1", data: { name: true } })).toThrow(
			/data\.name/,
		);
	});
});

describe("parseSessionSnapshot", () => {
	const snapshot = {
		sessionId: "s1",
		runtimeId: "omp",
		status: "ready",
		cursor: 4,
		retainedFrom: 1,
		cwd: "/repo",
		title: null,
		model: {
			provider: "provider",
			modelId: "model",
			modelName: "Model",
			thinkingLevel: "high",
			thinkingLevels: ["auto", "low", "high"],
		},
	};

	it("accepts what the host reports", () => {
		expect(parseSessionSnapshot(snapshot)).toEqual(snapshot);
	});

	it("rejects a status it does not know", () => {
		expect(() => parseSessionSnapshot({ ...snapshot, status: "confused" })).toThrow(
			/session snapshot\.status/,
		);
	});

	it("rejects a cursor that is not a number", () => {
		expect(() => parseSessionSnapshot({ ...snapshot, cursor: "4" })).toThrow(
			/session snapshot\.cursor/,
		);
	});

	it("rejects a model without a name", () => {
		expect(() =>
			parseSessionSnapshot({ ...snapshot, model: { provider: "p", modelId: "m" } }),
		).toThrow(/session snapshot\.model\.modelName/);
	});
});

describe("interactions fixture", () => {
	it("parses and contains every UI request variant", () => {
		const script = parseEventScript(interactions);
		const kinds = script.steps.flatMap((step) =>
			step.kind === "emit" && step.event.type === "ui-requested" ? [step.event.request.kind] : [],
		);
		expect(kinds).toEqual(["input", "editor", "ask", "form", "confirm"]);
	});
});
