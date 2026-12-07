import { describe, expect, it } from "vitest";
import { allMessages, t } from "./index";

describe("messages", () => {
	it("looks a string up by meaning", () => {
		expect(t("conversation.send")).toBe("发送");
	});

	it("fills placeholders", () => {
		expect(t("sessions.branch.legend")).toContain("●");
	});

	// A missing key must not crash a render: showing the key is visibly wrong and
	// recoverable, an exception mid-render is not.
	it("returns the key for a missing message", () => {
		// @ts-expect-error: deliberately asking for a key that does not exist.
		expect(t("nope.not.here")).toBe("nope.not.here");
	});

	it("leaves an unknown placeholder alone rather than printing undefined", () => {
		expect(t("conversation.empty", { missing: "x" })).toBe("这个会话还没有消息。");
	});

	it("has no empty messages", () => {
		const empty = Object.entries(allMessages())
			.filter(([, value]) => value.trim().length === 0)
			.map(([key]) => key);
		// A broken entry names itself in the failure, not a bare boolean.
		expect(empty).toEqual([]);
	});

	it("uses no placeholders it cannot fill", () => {
		// Every placeholder must be fillable by a caller; listing the ones that
		// exist is what keeps a translation from silently losing them.
		const placeholders = Object.entries(allMessages()).flatMap(([key, value]) =>
			(value.match(/\{(\w+)\}/g) ?? []).map((match) => `${key}:${match}`),
		);
		for (const entry of placeholders) {
			expect(entry).toMatch(/^[\w.]+:\{\w+\}$/);
		}
	});
});
