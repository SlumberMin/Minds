import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ApprovalPolicy } from "../../../bridge";
import { useApprovalPolicyStore } from "./approval-policy-store";

const mock = vi.hoisted(() => ({
	approvalPolicy: vi.fn<() => Promise<ApprovalPolicy | null>>(),
	setApprovalPolicy: vi.fn<(policy: ApprovalPolicy) => Promise<ApprovalPolicy | null>>(),
	resetApprovalPresets: vi.fn<() => Promise<ApprovalPolicy | null>>(),
}));

vi.mock("../../../bridge/approval", async (importOriginal) => {
	const actual = await importOriginal<typeof import("../../../bridge/approval")>();
	return { ...actual, ...mock };
});

const EMPTY: ApprovalPolicy = {
	mode: "ask-before-write",
	rules: { presetVersion: 0, customized: false, rules: [] },
	hooks: [],
};

const HOSTED: ApprovalPolicy = {
	mode: "ask-before-write",
	rules: {
		presetVersion: 1,
		customized: false,
		rules: [
			{
				id: "file-preset-ssh",
				source: "preset",
				path: "~/.ssh/",
				isDirectory: true,
				read: "ask",
				write: "ask",
				delete: "deny",
			},
		],
	},
	hooks: [],
};

const hook = {
	id: "h1",
	event: "permission-request" as const,
	command: "node hook.cjs",
	timeoutS: 10,
};

/** Every edit writes through, so the host's answer is what the store keeps. */
function answerWithSaved(): void {
	mock.setApprovalPolicy.mockImplementation(async (policy) => policy);
}

beforeEach(() => {
	vi.resetAllMocks();
	localStorage.clear();
	useApprovalPolicyStore.setState({ policy: EMPTY, loaded: false, hosted: true, error: null });
});

describe("approval policy store", () => {
	it("takes the policy the host holds", async () => {
		mock.approvalPolicy.mockResolvedValue(HOSTED);
		await useApprovalPolicyStore.getState().ensureLoaded();
		const state = useApprovalPolicyStore.getState();
		expect(state.hosted).toBe(true);
		expect(state.error).toBeNull();
		expect(state.policy.rules.rules.map((rule) => rule.id)).toEqual(["file-preset-ssh"]);
	});

	it("writes an edited table back and keeps what the host answered", async () => {
		mock.approvalPolicy.mockResolvedValue(HOSTED);
		await useApprovalPolicyStore.getState().ensureLoaded();
		answerWithSaved();
		useApprovalPolicyStore.getState().add("~/.docker/");

		const written = mock.setApprovalPolicy.mock.calls[0]?.[0];
		expect(written?.rules.rules[0]?.path).toBe("~/.docker/");
		expect(written?.rules.rules[0]?.source).toBe("custom");
		await vi.waitFor(() => {
			expect(useApprovalPolicyStore.getState().policy.rules.rules[0]?.path).toBe("~/.docker/");
		});
		expect(useApprovalPolicyStore.getState().error).toBeNull();
	});

	it("says so when the host could not save the change", async () => {
		mock.approvalPolicy.mockResolvedValue(HOSTED);
		await useApprovalPolicyStore.getState().ensureLoaded();
		mock.setApprovalPolicy.mockRejectedValue(new Error("disk full"));
		useApprovalPolicyStore.getState().setDecision("file-preset-ssh", "read", "allow");

		await vi.waitFor(() => {
			expect(useApprovalPolicyStore.getState().error).toContain("没能保存");
		});
	});

	it("never writes over a policy it could not read", async () => {
		mock.approvalPolicy.mockRejectedValue(new Error("bad frame"));
		await useApprovalPolicyStore.getState().ensureLoaded();
		const state = useApprovalPolicyStore.getState();
		expect(state.hosted).toBe(false);
		expect(state.error).toContain("读不出来");

		useApprovalPolicyStore.getState().add("~/.docker/");
		expect(mock.setApprovalPolicy).not.toHaveBeenCalled();
	});

	it("stays usable in a browser preview without pretending to save", async () => {
		mock.approvalPolicy.mockResolvedValue(null);
		await useApprovalPolicyStore.getState().ensureLoaded();
		useApprovalPolicyStore.getState().addHook(hook);

		const state = useApprovalPolicyStore.getState();
		expect(state.hosted).toBe(false);
		expect(state.policy.hooks).toEqual([hook]);
		expect(mock.setApprovalPolicy).not.toHaveBeenCalled();
	});

	it("waits for the host's copy before writing an edit made too early", async () => {
		mock.approvalPolicy.mockResolvedValue(HOSTED);
		answerWithSaved();
		useApprovalPolicyStore.getState().setMode("yolo");

		await vi.waitFor(() => {
			expect(useApprovalPolicyStore.getState().policy.mode).toBe("yolo");
		});
		const written = mock.setApprovalPolicy.mock.calls[0]?.[0];
		expect(written?.rules.rules.map((rule) => rule.id)).toEqual(["file-preset-ssh"]);
	});

	it("carries an install's own rules, hooks and mode into the host once", async () => {
		localStorage.setItem(
			"minds.settings.pathRules",
			JSON.stringify({ presetVersion: 1, customized: true, rules: HOSTED.rules.rules }),
		);
		localStorage.setItem("minds.settings.hooks", JSON.stringify([hook]));
		localStorage.setItem("minds.setup.approvalMode", "read-only");
		mock.approvalPolicy.mockResolvedValue(EMPTY);
		answerWithSaved();

		await useApprovalPolicyStore.getState().ensureLoaded();
		const written = mock.setApprovalPolicy.mock.calls[0]?.[0];
		expect(written?.mode).toBe("read-only");
		expect(written?.rules.rules[0]?.id).toBe("file-preset-ssh");
		expect(written?.hooks).toEqual([hook]);
		expect(useApprovalPolicyStore.getState().policy.mode).toBe("read-only");

		// A second start leaves the host's own copy alone.
		mock.setApprovalPolicy.mockClear();
		useApprovalPolicyStore.setState({ policy: EMPTY, loaded: false, hosted: true, error: null });
		await useApprovalPolicyStore.getState().ensureLoaded();
		expect(mock.setApprovalPolicy).not.toHaveBeenCalled();
	});

	it("restores presets through the host", async () => {
		mock.approvalPolicy.mockResolvedValue(HOSTED);
		await useApprovalPolicyStore.getState().ensureLoaded();
		mock.resetApprovalPresets.mockResolvedValue(HOSTED);
		await useApprovalPolicyStore.getState().resetPresets();
		expect(useApprovalPolicyStore.getState().policy).toEqual(HOSTED);
	});

	it("removes a hook by id and keeps the rest", async () => {
		mock.approvalPolicy.mockResolvedValue({ ...HOSTED, hooks: [hook, { ...hook, id: "h2" }] });
		await useApprovalPolicyStore.getState().ensureLoaded();
		answerWithSaved();
		useApprovalPolicyStore.getState().removeHook("h1");
		await vi.waitFor(() => {
			expect(useApprovalPolicyStore.getState().policy.hooks.map((entry) => entry.id)).toEqual([
				"h2",
			]);
		});
	});
});
