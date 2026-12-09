import { describe, expect, it } from "vitest";
import { taskWorkspaceFor } from "./task-workspace-store";

describe("task workspace", () => {
	it("answers for the session it was bound to", () => {
		expect(taskWorkspaceFor({ sessionId: "a", workspaceId: "w1" }, "a")).toBe("w1");
	});

	it("never leaks into another session", () => {
		expect(taskWorkspaceFor({ sessionId: "a", workspaceId: "w1" }, "b")).toBeNull();
		expect(taskWorkspaceFor({ sessionId: "a", workspaceId: "w1" }, null)).toBeNull();
	});

	it("is empty for a task started outside any project", () => {
		expect(taskWorkspaceFor({ sessionId: "a", workspaceId: null }, "a")).toBeNull();
	});
});
