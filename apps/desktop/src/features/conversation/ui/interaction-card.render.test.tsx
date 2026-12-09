import type { UiRequest } from "@minds/runtime-contract";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovalPreview } from "../../../bridge";
import { useConversationStore } from "../model/conversation-store";
import { InteractionCard } from "./interaction-card";

const mock = vi.hoisted(() => ({
	reviewApproval:
		vi.fn<(sessionId: string, requestId: string) => Promise<ApprovalPreview | null>>(),
}));

vi.mock("../../../bridge/approval", async (importOriginal) => {
	const actual = await importOriginal<typeof import("../../../bridge/approval")>();
	return { ...actual, reviewApproval: mock.reviewApproval };
});

type Approval = Extract<UiRequest, { kind: "approval" }>;

// Client rendering, not `renderToStaticMarkup`: zustand serves its initial
// snapshot to a server render, so a store set with `setState` would be ignored.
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

const mounted: { root: Root; container: HTMLElement }[] = [];

async function render(
	request: Approval,
	onAnswer: (answer: unknown) => Promise<void> = async () => undefined,
): Promise<HTMLElement> {
	const container = document.createElement("div");
	document.body.append(container);
	const root = createRoot(container);
	mounted.push({ root, container });
	await act(async () => {
		root.render(<InteractionCard request={request} onAnswer={onAnswer} />);
	});
	return container;
}

const buttons = (container: HTMLElement): HTMLButtonElement[] => [
	...container.querySelectorAll("button"),
];

describe("approval card", () => {
	beforeEach(() => {
		vi.resetAllMocks();
		useConversationStore.setState({ sessionId: "s1" });
	});

	afterEach(async () => {
		for (const { root, container } of mounted.splice(0)) {
			await act(async () => {
				root.unmount();
			});
			container.remove();
		}
	});

	it("says nothing about paths until the host has answered", async () => {
		mock.reviewApproval.mockResolvedValue(null);
		const container = await render(approval([{ path: "/home/u/.ssh/config", access: "write" }]));
		expect(container.textContent).toContain("/home/u/.ssh/config");
		expect(container.textContent).not.toContain("命中");
		// Nothing is known, so nothing is disabled: a refusal is the host's to make.
		expect(buttons(container).every((button) => !button.disabled)).toBe(true);
	});

	it("names the rule each path hit and the decision the host gives it", async () => {
		mock.reviewApproval.mockResolvedValue({
			paths: [
				{ path: "/home/u/.ssh/config", access: "read", decision: "allow", rule: "~/.ssh/config" },
				{ path: "/home/u/.ssh/id_ed25519", access: "write", decision: "ask", rule: "~/.ssh/" },
				{ path: "/home/u/project/a.ts", access: "write", decision: "ask", rule: null },
			],
			blockedChoices: [],
		});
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

	it("disables exactly the choices the host would refuse", async () => {
		mock.reviewApproval.mockResolvedValue({
			paths: [
				{
					path: "/home/u/.aws/credentials",
					access: "write",
					decision: "deny",
					rule: "~/.aws/",
				},
			],
			blockedChoices: ["allow"],
		});
		const container = await render(
			approval([{ path: "/home/u/.aws/credentials", access: "write" }]),
		);
		expect(container.textContent).toContain("命中 ~/.aws/：拒绝");
		expect(container.querySelector('[role="note"]')?.textContent).toContain(
			"你的路径规则拒绝其中至少一条",
		);
		// Both choices stay visible; only the one the host named is disabled.
		expect(buttons(container).map((button) => button.textContent)).toEqual(["允许", "拒绝"]);
		expect(buttons(container)[0]?.disabled).toBe(true);
		expect(buttons(container)[1]?.disabled).toBe(false);
	});

	// The real write-approval frame has two approves and one deny. Disabling
	// only the first button left a second approve clickable after the user's
	// own rule had refused the write.
	it("disables every approve option, whatever order the runtime sends", async () => {
		mock.reviewApproval.mockResolvedValue({
			paths: [
				{
					path: "/home/u/.aws/credentials",
					access: "write",
					decision: "deny",
					rule: "~/.aws/",
				},
			],
			blockedChoices: ["approve", "session"],
		});
		const threeOptions: Approval = {
			...approval([{ path: "/home/u/.aws/credentials", access: "write" }]),
			choices: [
				{ id: "approve", label: "Approve", intent: "approve" },
				{ id: "session", label: "Approve write for this session", intent: "approve" },
				{ id: "deny", label: "Deny", intent: "deny" },
			],
		};
		const container = await render(threeOptions);
		expect(buttons(container).map((button) => button.textContent)).toEqual([
			"Approve",
			"Approve write for this session",
			"Deny",
		]);
		expect(buttons(container)[0]?.disabled).toBe(true);
		expect(buttons(container)[1]?.disabled).toBe(true);
		expect(buttons(container)[2]?.disabled).toBe(false);
	});

	it("keeps a deny live even when the runtime puts it first", async () => {
		mock.reviewApproval.mockResolvedValue({
			paths: [
				{
					path: "/home/u/.aws/credentials",
					access: "write",
					decision: "deny",
					rule: "~/.aws/",
				},
			],
			blockedChoices: ["approve"],
		});
		const reordered: Approval = {
			...approval([{ path: "/home/u/.aws/credentials", access: "write" }]),
			choices: [
				{ id: "deny", label: "Deny", intent: "deny" },
				{ id: "approve", label: "Approve", intent: "approve" },
			],
		};
		const container = await render(reordered);
		expect(buttons(container)[0]?.disabled).toBe(false);
		expect(buttons(container)[1]?.disabled).toBe(true);
	});

	it("asks the host about the session the request belongs to", async () => {
		mock.reviewApproval.mockResolvedValue(null);
		await render(approval([{ path: "c.txt", access: "write" }]));
		expect(mock.reviewApproval).toHaveBeenCalledWith("s1", "r1");
	});

	it("shows the host's reason when it refuses an answer", async () => {
		mock.reviewApproval.mockResolvedValue(null);
		const refusal = Object.assign(new Error("钩子 guard 拒绝了这个操作。"), {
			code: "approval-denied",
		});
		const container = await render(approval([{ path: "c.txt", access: "write" }]), async () => {
			throw refusal;
		});
		await act(async () => {
			buttons(container)[0]?.click();
		});
		const alert = container.querySelector('[role="alert"]')?.textContent ?? "";
		expect(alert).toContain("宿主拒绝了这个答复");
		expect(alert).toContain("钩子 guard 拒绝了这个操作。");
		// The card is answerable again rather than stuck spinning.
		expect(buttons(container).every((button) => !button.disabled)).toBe(true);
	});

	it("reports a plain failure without blaming the host", async () => {
		mock.reviewApproval.mockResolvedValue(null);
		const container = await render(approval([{ path: "c.txt", access: "write" }]), async () => {
			throw new Error("会话已关闭");
		});
		await act(async () => {
			buttons(container)[0]?.click();
		});
		const alert = container.querySelector('[role="alert"]')?.textContent ?? "";
		expect(alert).toContain("提交失败");
		expect(alert).not.toContain("宿主拒绝");
	});
});
