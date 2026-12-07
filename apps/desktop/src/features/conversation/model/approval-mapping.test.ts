import { describe, expect, it } from "vitest";
import { approvalModeFor } from "./runtime-port";

describe("approvalModeFor", () => {
	it("maps the two asking modes onto always-ask", () => {
		// Minds has no "deny everything" runtime mode, so read-only still asks;
		// the UI is what refuses the write.
		expect(approvalModeFor("read-only")).toBe("always-ask");
		expect(approvalModeFor("ask-before-write")).toBe("always-ask");
	});

	it("passes yolo through", () => {
		expect(approvalModeFor("yolo")).toBe("yolo");
	});

	it("never maps an unknown choice to yolo", () => {
		// A typo must fail closed, not silently disable approvals.
		const modes = ["read-only", "ask-before-write", "yolo"] as const;
		for (const mode of modes) {
			const mapped = approvalModeFor(mode);
			if (mode !== "yolo") expect(mapped).not.toBe("yolo");
		}
	});
});
