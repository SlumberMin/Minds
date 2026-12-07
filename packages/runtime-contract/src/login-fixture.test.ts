import { describe, expect, it } from "vitest";
import raw from "../fixtures/login-flow.json";
import { parseEventScript } from "./script-parse";

/**
 * The login fixture drives the `open-url` card.
 *
 * Parsed here rather than only at runtime, because a malformed script is
 * silently ignored by the replay port — which looks exactly like "the feature
 * does not work" and sends you looking in the wrong place.
 */
describe("login-flow fixture", () => {
	it("parses into the documented number of steps", () => {
		expect(parseEventScript(raw).steps.length).toBe(7);
	});

	it("carries an open-url request the host must answer", () => {
		const script = parseEventScript(raw);
		const requested = script.steps.find(
			(step) => step.kind === "emit" && step.event.type === "ui-requested",
		);
		if (requested?.kind !== "emit" || requested.event.type !== "ui-requested") {
			throw new Error("fixture has no ui-requested step");
		}
		expect(requested.event.request.kind).toBe("open-url");
	});
});
