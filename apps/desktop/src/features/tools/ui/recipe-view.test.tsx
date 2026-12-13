import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { parseRecipeResult, parseResult } from "../../../bridge/tools-result";
import { useConversationStore } from "../../conversation/model/conversation-store";
import { executeRecipe, executeTool, listRecipes, pipelineExecutor } from "../api/tools-api";
import fixture from "../api/tools-fixture.json";
import { runPipeline } from "../model/pipeline-run";
import { RecipeView } from "./recipe-view";

vi.mock("../../../bridge/tools", async (original) => ({
	...(await original<typeof import("../../../bridge/tools")>()),
	executeRecipe: vi.fn(),
	executeTool: vi.fn(),
	listRecipes: vi.fn(),
}));

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

describe("tool workspace session binding", () => {
	let container: HTMLElement;
	let root: Root;
	const button = (label: string) => {
		const target = [...container.querySelectorAll("button")].find((item) =>
			item.textContent?.includes(label),
		);
		if (!target) throw new Error(label);
		return target;
	};

	beforeEach(async () => {
		vi.resetAllMocks();
		vi.mocked(listRecipes).mockResolvedValue([fixture.summary]);
		useConversationStore.setState({ sessionId: null, phase: "idle" });
		container = document.createElement("div");
		document.body.append(container);
		root = createRoot(container);
		await act(async () => {
			root.render(<RecipeView />);
		});
		await act(async () => button(fixture.summary.name).click());
	});

	afterEach(async () => {
		await act(async () => root.unmount());
		container.remove();
		useConversationStore.setState({ sessionId: null, phase: "idle" });
	});

	it("requires a live conversation, sends the listed ID, and reports continued errors", async () => {
		expect(button("运行配方").disabled).toBe(true);
		await act(async () => useConversationStore.setState({ sessionId: "B", phase: "ready" }));
		vi.mocked(executeRecipe).mockResolvedValueOnce(parseRecipeResult(fixture.recipe));
		await act(async () => button("运行配方").click());
		expect(executeRecipe).toHaveBeenCalledWith("actual-id", {}, "B");
		expect(container.textContent).toContain("失败");
		expect(container.textContent).toContain("已跳过");
		expect(button("运行配方").disabled).toBe(false);
	});

	it("does not invoke a recipe with a JSON array and recovers after a rejection", async () => {
		await act(async () => useConversationStore.setState({ sessionId: "A", phase: "settled" }));
		const input = container.querySelector("textarea");
		if (!input) throw new Error("missing inputs");
		const change = async (value: string) => {
			await act(async () => {
				Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")?.set?.call(
					input,
					value,
				);
				input.dispatchEvent(new Event("input", { bubbles: true }));
			});
		};
		await change("[]");
		await act(async () => button("运行配方").click());
		expect(executeRecipe).not.toHaveBeenCalled();
		expect(container.textContent).toContain("失败");
		await change('{"n":7}');
		vi.mocked(executeRecipe).mockRejectedValueOnce(new Error("timed out"));
		await act(async () => button("运行配方").click());
		expect(executeRecipe).toHaveBeenCalledWith("actual-id", { n: 7 }, "A");
		expect(container.querySelector('[role="alert"]')?.textContent).toContain("运行失败");
		const details = container.querySelector<HTMLDetailsElement>('[role="alert"] details');
		if (!details) throw new Error("missing error details");
		await act(async () => {
			details.open = true;
			details.dispatchEvent(new Event("toggle"));
		});
		expect(container.textContent).toContain("timed out");
		expect(button("运行配方").disabled).toBe(false);
	});

	it("keeps a pipeline on one session and stops at a returned error", async () => {
		const first = parseResult(fixture.recipe.stepResults[0]?.output);
		vi.mocked(executeTool)
			.mockResolvedValueOnce(first)
			.mockResolvedValueOnce(parseResult(fixture.failure));
		const statuses: string[] = [];
		const result = await runPipeline(
			["a", "b", "c"].map((id) => ({ id, toolId: id })),
			[
				{ from: "a", to: "b" },
				{ from: "b", to: "c" },
			],
			pipelineExecutor("A"),
			(id, status) => statuses.push(`${id}:${status}`),
		);
		expect(executeTool).toHaveBeenCalledTimes(2);
		expect(executeTool).toHaveBeenLastCalledWith("b", { input: first }, "A");
		expect(statuses).toContain("c:skipped");
		expect(result.ok).toBe(false);
	});
});
