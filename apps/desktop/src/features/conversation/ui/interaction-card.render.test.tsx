import type { UiRequest } from "@minds/runtime-contract";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { addCustomRule, defaultRuleSet } from "../../settings/model/path-rules";
import { usePathRulesStore } from "../../settings/model/path-rules-store";
import { InteractionCard } from "./interaction-card";

type Approval = Extract<UiRequest, { kind: "approval" }>;

// Client rendering, not `renderToStaticMarkup`: zustand serves its initial
// snapshot to a server render, so a table set with `setState` would be ignored.
Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

const approval = (paths: Approval["paths"]): Approval => ({
	kind: "approval",
	requestId: "r1",
	title: "允许写入？",
	tool: "write",
	callId: null,
	choices: [
		{ id: "allow", label: "允许", intent: "approve" },
		{ id: "deny", label: "拒绝", intent: "deny" },
	],
	paths,
	confidence: "exact",
});

const denying = (path: string) =>
	addCustomRule(
		defaultRuleSet(),
		{ path, isDirectory: true, read: "allow", write: "deny", delete: "deny" },
		"custom-1",
	);

const mounted: { root: Root; container: HTMLElement }[] = [];

async function render(request: Approval): Promise<HTMLElement> {
	const container = document.createElement("div");
	document.body.append(container);
	const root = createRoot(container);
	mounted.push({ root, container });
	await act(async () => {
		root.render(<InteractionCard request={request} onAnswer={async () => undefined} />);
	});
	return container;
}

describe("approval card path annotation", () => {
	beforeEach(() => {
		localStorage.setItem("minds.setup.approvalMode", "ask-before-write");
		usePathRulesStore.setState({ set: defaultRuleSet(), matchOptions: null });
	});

	afterEach(async () => {
		for (const { root, container } of mounted.splice(0)) {
			await act(async () => {
				root.unmount();
			});
			container.remove();
		}
	});

	it("says nothing about paths until the home directory is known", async () => {
		const container = await render(approval([{ path: "/home/u/.ssh/config", access: "write" }]));
		expect(container.textContent).toContain("/home/u/.ssh/config");
		expect(container.textContent).not.toContain("命中");
	});

	it("names the rule each path hit and the decision it implies", async () => {
		usePathRulesStore.setState({ matchOptions: { home: "/home/u" } });
		const container = await render(
			approval([
				{ path: "/home/u/.ssh/config", access: "read" },
				{ path: "/home/u/.ssh/id_ed25519", access: "write" },
				{ path: "/home/u/project/a.ts", access: "write" },
			]),
		);
		const text = container.textContent ?? "";
		expect(text).toContain("命中 ~/.ssh/config：允许");
		expect(text).toContain("命中 ~/.ssh/：询问");
		expect(text).toContain("未命中规则：询问");
		expect(container.querySelector('[role="note"]')).toBeNull();
	});

	it("warns and disables the approve choice when the user's own table denies a path", async () => {
		usePathRulesStore.setState({ set: denying("~/.aws/"), matchOptions: { home: "/home/u" } });
		const container = await render(
			approval([{ path: "/home/u/.aws/credentials", access: "write" }]),
		);
		await act(async () => {
			await Promise.resolve();
		});
		expect(container.textContent).toContain("命中 ~/.aws/：拒绝");
		expect(container.querySelector('[role="note"]')?.textContent).toContain(
			"你的路径规则拒绝其中至少一条",
		);
		expect(container.querySelector(".text-destructive")).not.toBeNull();
		// Both choices stay visible, but the primary (approve) one is disabled:
		// a deny can tighten, never silently approve on the user's behalf.
		const buttons = [...container.querySelectorAll("button")];
		expect(buttons.map((button) => button.textContent)).toEqual(["允许", "拒绝"]);
		expect(buttons[0]?.disabled).toBe(true);
		expect(buttons[1]?.disabled).toBe(false);
	});

	// The real write-approval frame has two approves and one deny. Disabling
	// only the first button left a second approve clickable after the user's
	// own rule had refused the write.
	it("disables every approve option, whatever order the runtime sends", async () => {
		usePathRulesStore.setState({ set: denying("~/.aws/"), matchOptions: { home: "/home/u" } });
		const threeOptions: Approval = {
			...approval([{ path: "/home/u/.aws/credentials", access: "write" }]),
			choices: [
				{ id: "approve", label: "Approve", intent: "approve" },
				{ id: "session", label: "Approve write for this session", intent: "approve" },
				{ id: "deny", label: "Deny", intent: "deny" },
			],
		};
		const container = await render(threeOptions);
		await act(async () => {
			await Promise.resolve();
		});
		const buttons = [...container.querySelectorAll("button")];
		expect(buttons.map((button) => button.textContent)).toEqual([
			"Approve",
			"Approve write for this session",
			"Deny",
		]);
		expect(buttons[0]?.disabled).toBe(true);
		expect(buttons[1]?.disabled).toBe(true);
		expect(buttons[2]?.disabled).toBe(false);
	});

	it("keeps a deny live even when the runtime puts it first", async () => {
		usePathRulesStore.setState({ set: denying("~/.aws/"), matchOptions: { home: "/home/u" } });
		const reordered: Approval = {
			...approval([{ path: "/home/u/.aws/credentials", access: "write" }]),
			choices: [
				{ id: "deny", label: "Deny", intent: "deny" },
				{ id: "approve", label: "Approve", intent: "approve" },
			],
		};
		const container = await render(reordered);
		await act(async () => {
			await Promise.resolve();
		});
		const buttons = [...container.querySelectorAll("button")];
		expect(buttons[0]?.disabled).toBe(false);
		expect(buttons[1]?.disabled).toBe(true);
	});

	it("keeps a rule's own deny even when the mode would loosen an ask", async () => {
		localStorage.setItem("minds.setup.approvalMode", "yolo");
		usePathRulesStore.setState({ set: denying("~/.kube/"), matchOptions: { home: "/home/u" } });
		const container = await render(approval([{ path: "/home/u/.kube/config", access: "write" }]));
		expect(container.textContent).toContain("命中 ~/.kube/：拒绝");
	});
});
