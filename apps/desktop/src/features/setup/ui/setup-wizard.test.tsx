import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SetupShell } from "../../../app/setup-shell";
import { useApprovalPolicyStore } from "../../settings/model/approval-policy-store";
import { PersonalitySection } from "../../settings/ui/personality-section";
import { setupCompleted, useWizardStore } from "../model/wizard-store";

const invoke = vi.hoisted(() => vi.fn<(command: string, args?: unknown) => Promise<unknown>>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("../../../bridge/host", () => ({ isTauriHost: true }));
vi.mock("../../../bridge", async () => ({
	...(await import("../../../bridge/approval")),
	...(await import("../../../bridge/capability")),
	...(await import("../../../bridge/personality")),
	isTauriHost: true,
}));

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

const engine = {
	version: "19.4.6",
	expected: "19.4.6",
	source: "system-path",
	path: "C:/Program Files/Example/engine.exe",
	models: 9,
};

const policy = {
	mode: "ask-before-write",
	rules: { presetVersion: 1, customized: true, rules: [] },
	hooks: [],
};

const readOnly = { ...policy, mode: "read-only" };

const preferences = {
	style: "friendly",
	styles: ["concise", "friendly", "thorough"],
	prefs: { noEmojis: false, explainWhy: true, proactive: false, commentLang: "chinese" },
	reviewLevelKey: "strict",
};

function capability(state: string, id = "anysearch") {
	return {
		manifest: { id, name: id, kind: "mcp", policy: { summary: "示例" } },
		status: { state, reason: "暂不可用" },
	};
}

let root: Root;
let container: HTMLElement;

function button(label: string) {
	const result = [...container.querySelectorAll("button")].find(
		(item) => (item.getAttribute("aria-label") ?? item.textContent) === label,
	);
	if (!result) throw new Error(`找不到 ${label}，当前内容 ${container.textContent}`);
	return result;
}

function input(label: string) {
	const result = container.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`);
	if (!result) throw new Error(`找不到 ${label}`);
	return result;
}

async function click(target: string | HTMLElement) {
	await act(async () => {
		(typeof target === "string" ? button(target) : target).click();
	});
}

async function reachCapabilities() {
	invoke.mockResolvedValueOnce(preferences).mockResolvedValueOnce([]);
	await click("继续");
	await click("跳过此步");
}

async function selectReadOnly() {
	const radio = container.querySelector<HTMLInputElement>('input[value="read-only"]');
	if (!radio) throw new Error("未提供只读选项");
	await click(radio);
}

describe("optional first-run setup", () => {
	beforeEach(async () => {
		invoke.mockReset();
		localStorage.clear();
		localStorage.setItem("minds.onboarding.seen", "1");
		useApprovalPolicyStore.setState(useApprovalPolicyStore.getInitialState());
		useWizardStore.setState({
			...useWizardStore.getInitialState(),
			step: "configuring",
			detected: engine,
		});
		vi.spyOn(window, "matchMedia").mockReturnValue({ matches: true } as MediaQueryList);
		container = document.createElement("div");
		document.body.append(container);
		root = createRoot(container);
		await act(async () => {
			root.render(<SetupShell />);
		});
		await act(async () => vi.dynamicImportSettled());
	});

	afterEach(async () => {
		await act(async () => root.unmount());
		container.remove();
		vi.restoreAllMocks();
	});

	it("lets a user with nine models continue without implying login or asking them to sign in", async () => {
		expect(container.textContent).toContain("已找到 9 个对话模型，可以直接继续");
		expect(container.textContent).not.toMatch(/system-path|登录|omp setup|已经配置好了/);
		const details = container.querySelector("details");
		expect(details?.open).toBe(false);
		expect(details?.textContent).toContain("本机安装（系统路径）");
		expect(details?.textContent).toContain(engine.path);
		expect(invoke).not.toHaveBeenCalled();
		invoke.mockResolvedValueOnce(preferences);
		await click("继续");
		expect(invoke).toHaveBeenCalledTimes(1);
		expect(invoke).toHaveBeenCalledWith("personality_snapshot");
	});

	it("keeps manual setup inside collapsed details when no models are detected", async () => {
		await act(async () => {
			useWizardStore.setState({ detected: { ...engine, models: 0 } });
		});
		expect(container.textContent).toContain("暂时没有检测到可用模型");
		const details = container.querySelector("details");
		expect(details?.open).toBe(false);
		expect(details?.querySelector("code")?.textContent).toBe("omp setup");
		expect(details?.textContent).toContain(engine.path);
		expect(button("重新检查模型").disabled).toBe(false);
		expect(invoke).not.toHaveBeenCalled();
		invoke.mockResolvedValueOnce(preferences);
		await click("稍后在设置里配置");
		expect(useWizardStore.getState().providerConfigured).toBe(false);
		expect(invoke).toHaveBeenCalledTimes(1);
	});

	it("skips edits and selections without changing existing settings or installing anything", async () => {
		invoke
			.mockResolvedValueOnce(preferences)
			.mockResolvedValueOnce([
				capability("not-installed"),
				capability("ready", "context7"),
				capability("disabled", "hindsight"),
				capability("unsupported", "openui"),
			])
			.mockResolvedValueOnce(readOnly);
		await click("继续");
		expect(button("友好温和").getAttribute("aria-pressed")).toBe("true");
		await click("简洁直接");
		await click("跳过此步");
		expect(input("选择 context7").checked).toBe(true);
		for (const name of ["context7", "hindsight", "openui"]) {
			expect(input(`选择 ${name}`).disabled).toBe(true);
		}
		await click(input("选择 anysearch"));
		expect(button("安装").disabled).toBe(false);
		await click("跳过此步");
		expect(container.querySelector<HTMLInputElement>("input:checked")?.value).toBe("read-only");
		expect(setupCompleted()).toBe(false);
		await click("完成设置");
		expect(setupCompleted()).toBe(true);
		expect(invoke.mock.calls.map(([command]) => command)).toEqual([
			"personality_snapshot",
			"capability_list",
			"approval_policy",
		]);
	});

	it("cannot complete or submit the default after an unreadable policy", async () => {
		await reachCapabilities();
		invoke.mockRejectedValueOnce("读取失败").mockResolvedValueOnce(readOnly);
		await click("跳过此步");
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("无法确认");
		expect(container.querySelector('input[type="radio"]')).toBeNull();
		await useWizardStore.getState().finish();
		expect(setupCompleted()).toBe(false);
		await click("重新读取权限");
		expect(container.querySelector<HTMLInputElement>("input:checked")?.value).toBe("read-only");
		await click("完成设置");
		expect(invoke.mock.calls.slice(2).map(([command]) => command)).toEqual([
			"approval_policy",
			"approval_policy",
		]);
		expect(setupCompleted()).toBe(true);
	});

	it("waits for the chosen mode to be acknowledged before opening the workbench", async () => {
		await reachCapabilities();
		let acknowledge: () => void = () => {
			throw new Error("没有提交权限");
		};
		invoke.mockResolvedValueOnce(policy).mockImplementationOnce(
			() =>
				new Promise((resolve) => {
					acknowledge = () => resolve(readOnly);
				}),
		);
		await click("跳过此步");
		await selectReadOnly();
		await click("完成设置");
		try {
			expect(button("正在保存权限…").disabled).toBe(true);
			expect(invoke).toHaveBeenLastCalledWith(
				"set_approval_policy",
				expect.objectContaining({ next: readOnly }),
			);
			expect(useWizardStore.getState().step).toBe("choosing-mode");
			expect(setupCompleted()).toBe(false);
			await useWizardStore.getState().finish();
			expect(invoke).toHaveBeenCalledTimes(4);
		} finally {
			await act(async () => acknowledge());
		}
		expect(useWizardStore.getState().step).toBe("done");
		expect(setupCompleted()).toBe(true);
	});

	it.each(["error", "mismatch"])(
		"requires a fresh read after a save %s and retains the choice",
		async (result) => {
			await reachCapabilities();
			invoke.mockResolvedValueOnce(policy);
			if (result === "error") invoke.mockRejectedValueOnce("写入失败");
			else invoke.mockResolvedValueOnce(policy);
			invoke.mockResolvedValueOnce(policy).mockResolvedValueOnce(readOnly);
			await click("跳过此步");
			await selectReadOnly();
			await click("完成设置");
			expect(container.querySelector('[role="alert"]')?.textContent).toContain("未能确认");
			expect(setupCompleted()).toBe(false);
			expect(useWizardStore.getState().step).toBe("choosing-mode");
			await click("重新读取权限");
			expect(invoke).toHaveBeenLastCalledWith("approval_policy");
			expect(container.querySelector<HTMLInputElement>("input:checked")?.value).toBe("read-only");
			expect(setupCompleted()).toBe(false);
			await click("完成设置");
			expect(invoke).toHaveBeenLastCalledWith(
				"set_approval_policy",
				expect.objectContaining({ next: readOnly }),
			);
			expect(setupCompleted()).toBe(true);
		},
	);

	it("keeps the draft on failure and preserves every unedited preference on explicit save", async () => {
		invoke
			.mockResolvedValueOnce(preferences)
			.mockRejectedValueOnce("写入失败")
			.mockResolvedValueOnce(undefined)
			.mockResolvedValueOnce([]);
		await click("继续");
		await click("详细说明");
		await click("有更好的做法时主动建议");
		expect(invoke).toHaveBeenCalledTimes(1);
		await click("保存并继续");
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("写入失败");
		expect(button("详细说明").getAttribute("aria-pressed")).toBe("true");
		await click("保存并继续");
		expect(invoke).toHaveBeenNthCalledWith(3, "personality_save", {
			args: { ...preferences.prefs, style: "thorough", proactive: true, reviewLevel: "strict" },
		});
		expect(container.textContent).toContain("暂无可用能力");
	});

	it("automatically verifies only the selected capability", async () => {
		invoke
			.mockResolvedValueOnce(preferences)
			.mockResolvedValueOnce([capability("not-installed")])
			.mockResolvedValueOnce([capability("installed")])
			.mockResolvedValueOnce([capability("ready")]);
		await click("继续");
		await click("跳过此步");
		await click(input("选择 anysearch"));
		expect(invoke).toHaveBeenCalledTimes(2);
		expect(container.textContent).toContain("示例搜索");
		await click("安装");
		expect(invoke).toHaveBeenNthCalledWith(3, "capability_install", { id: "anysearch" });
		const status = () =>
			input("选择 anysearch").closest("li")?.querySelector("[aria-live]")?.textContent;
		expect(invoke).toHaveBeenLastCalledWith("capability_verify", { id: "anysearch" });
		expect(status()).toBe("已验证");
		expect(input("选择 anysearch").disabled).toBe(true);
	});

	it("continues a batch after a failure, reports each result and allows retry", async () => {
		const first = capability("not-installed");
		const second = capability("installed", "context-mode");
		invoke
			.mockResolvedValueOnce(preferences)
			.mockResolvedValueOnce([first, second])
			.mockRejectedValueOnce("配置冲突")
			.mockResolvedValueOnce([first, second])
			.mockResolvedValueOnce([first, capability("ready", "context-mode")]);
		await click("继续");
		await click("跳过此步");
		await click(input("选择 anysearch"));
		await click(input("选择 context-mode"));
		await click("安装并验证所选能力（2）");
		expect(invoke).toHaveBeenLastCalledWith("capability_verify", { id: "context-mode" });
		expect(container.textContent).toContain("已验证 1 项，失败 1 项");
		expect(container.textContent).toContain("配置冲突");
		expect(button("安装").disabled).toBe(false);
	});

	it("lets the user return, retry or skip when local settings cannot be read", async () => {
		invoke
			.mockRejectedValueOnce("读取失败")
			.mockResolvedValueOnce({ ...preferences, styles: [] })
			.mockRejectedValueOnce("无法读取能力列表")
			.mockResolvedValueOnce(preferences);
		await click("继续");
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("读取失败");
		await click("重新读取");
		expect(container.textContent).toContain("暂无可用的回复风格");
		await click("跳过此步");
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("无法读取能力列表");
		expect(button("跳过此步").disabled).toBe(false);
		await click("返回");
		expect(button("友好温和").getAttribute("aria-pressed")).toBe("true");
		expect(invoke.mock.calls.map(([command]) => command)).toEqual([
			"personality_snapshot",
			"personality_snapshot",
			"capability_list",
			"personality_snapshot",
		]);
	});

	it("still applies later style changes directly from settings", async () => {
		invoke
			.mockResolvedValueOnce(preferences)
			.mockResolvedValueOnce(undefined)
			.mockResolvedValueOnce({ ...preferences, style: "concise" });
		await act(async () => root.render(<PersonalitySection />));
		await click("简洁直接");
		expect(invoke).toHaveBeenNthCalledWith(2, "personality_save", {
			args: { ...preferences.prefs, style: "concise", reviewLevel: "strict" },
		});
		expect(button("简洁直接").getAttribute("aria-pressed")).toBe("true");
	});
});
