import { beforeEach, describe, expect, it, vi } from "vitest";
import sample from "../features/tools/api/tools-fixture.json";
import * as tools from "./tools";

const host = vi.hoisted(() => ({
	active: true,
	invoke: vi.fn<(...args: unknown[]) => Promise<unknown>>(),
}));
vi.mock("./host", () => ({
	get isTauriHost() {
		return host.active;
	},
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: host.invoke }));

beforeEach(() => {
	host.active = true;
	host.invoke.mockReset();
});

describe("tools IPC", () => {
	it("replays the Rust DTOs and preserves i64 precision and the actual session", async () => {
		host.invoke
			.mockResolvedValueOnce([sample.manifest])
			.mockResolvedValueOnce([sample.execution])
			.mockResolvedValueOnce([sample.permission])
			.mockResolvedValueOnce(sample.failure)
			.mockResolvedValueOnce([sample.summary])
			.mockResolvedValueOnce(sample.recipe);

		expect(await tools.listTools()).toMatchObject([{ ...sample.manifest, dependencies: [] }]);
		expect(await tools.listExecutions()).toEqual([sample.execution]);
		expect(await tools.listPermissions()).toEqual([sample.permission]);
		expect(await tools.executeTool("count", {}, "B")).toMatchObject(sample.failure);
		expect(host.invoke).toHaveBeenLastCalledWith("execute_tool", {
			toolId: "count",
			args: {},
			sessionId: "B",
		});
		const [selected] = await tools.listRecipes();
		expect(selected).toEqual(sample.summary);
		const result = await tools.executeRecipe(sample.summary.id, { n: 7 }, "B");
		expect(result).toMatchObject(sample.recipe);
		expect(host.invoke).toHaveBeenLastCalledWith("execute_recipe", {
			recipeId: "actual-id",
			inputs: { n: 7 },
			sessionId: "B",
		});
	});

	it("checks every executor variant, platform, annotations, schema and execution policy", async () => {
		for (const executor of [
			{ type: "native", function: "count" },
			{ type: "system", api: "uia" },
			{ type: "host-tool" },
			{ type: "mcp", server: "s", tool: "t" },
			{ type: "script", runtime: "power-shell", entry: "demo.ps1" },
		]) {
			host.invoke.mockResolvedValueOnce({ ...sample.manifest, executor });
			expect((await tools.getTool("count"))?.executor).toEqual(executor);
		}
		for (const change of [
			{ executor: { type: "mcp", server: "s" } },
			{ executor: { type: "script", entry: "a", runtime: "python3" } },
			{ executor: { type: "unknown" } },
			{ platform: ["windows", 0] },
			{ dependencies: [null] },
			{ category: "other" },
			{ annotations: { ...sample.manifest.annotations, requiresAdmin: 1 } },
			{ execution: { ...sample.manifest.execution, timeoutMs: -1 } },
			{ inputSchema: null },
			{ outputSchema: [] },
			{ inputSchema: { nested: undefined } },
			{ packId: 0 },
			{ execution: [] },
		]) {
			host.invoke.mockResolvedValueOnce([sample.manifest, { ...sample.manifest, ...change }]);
			await expect(tools.searchTools("test")).rejects.toThrow();
		}
	});

	it("validates result variants, artifact metadata and typed JSON content", async () => {
		const content = [
			{ type: "json", data: { k: [1, true] } },
			{ type: "image", artifact_id: "i" },
			{ type: "file", artifact_id: "f" },
			{ type: "resource", uri: "file:///example" },
		];
		const artifacts = [
			{
				id: "i",
				name: "image",
				mimeType: "image/png",
				size: 1,
				path: "/example",
				createdAt: "2026-12-13T00:00:00Z",
			},
		];
		const metadata = { durationMs: 2, exitCode: -1, toolVersion: "1", executor: "test" };
		for (const type of ["success", "cancelled", "timed-out"]) {
			const result = { status: { type }, content, artifacts, metadata };
			host.invoke.mockResolvedValueOnce(result);
			expect(await tools.executeTool("example", {}, null)).toEqual(result);
		}
		for (const change of [
			{ status: "success" },
			{ status: { type: "error", code: "oops" } },
			{ status: { type: "unknown" } },
			{ metadata: { durationMs: 1, exitCode: 0.5 } },
			{ metadata: { durationMs: "1" } },
			{ content: [{ type: "text", text: 1 }] },
			{ content: [{ type: "json", data: Infinity }] },
			{ content: [{ type: "file", artifactId: "f" }] },
			{ content: [{ type: "other" }] },
			{ artifacts: [{ ...artifacts[0], size: -1 }] },
		]) {
			host.invoke.mockResolvedValueOnce({ ...sample.failure, ...change });
			await expect(tools.executeTool("example", {}, null)).rejects.toThrow();
		}
	});

	it("keeps a successful output valid JSON when passed to the next tool", async () => {
		const response = sample.recipe.stepResults[0]?.output;
		host.invoke.mockResolvedValueOnce(response).mockResolvedValueOnce(response);
		const first = await tools.executeTool("first", {}, "A");
		await tools.executeTool("next", { input: first }, "A");
		expect(host.invoke).toHaveBeenLastCalledWith("execute_tool", {
			toolId: "next",
			args: { input: first },
			sessionId: "A",
		});
	});

	it("rejects malformed recipe branches, invalid inputs, and absent session IDs", async () => {
		await expect(tools.executeRecipe("id", {}, " ")).rejects.toThrow();
		await expect(tools.executeRecipe("id", { bad: NaN }, "A")).rejects.toThrow();
		expect(() => tools.toolInputs([])).toThrow();
		expect(host.invoke).not.toHaveBeenCalled();
		for (const step of [
			{ status: "success", output: sample.failure },
			{ status: "skipped", output: {} },
			{ status: "error", output: null },
			{ status: "other", output: null },
			{ status: "success", output: null },
		]) {
			host.invoke.mockResolvedValueOnce({ stepResults: [{ stepId: "id", ...step }] });
			await expect(tools.executeRecipe("id", {}, "A")).rejects.toThrow();
		}
		host.invoke.mockResolvedValueOnce({ stepResults: [] });
		await expect(tools.executeRecipe("id", {}, "A")).rejects.toThrow();
	});

	it("checks audit fields, permissions, graph entries, scalar results and unit returns", async () => {
		for (const change of [
			{ id: 1 },
			{ id: "9223372036854775808" },
			{ status: "ok" },
			{ timestamp: "bad" },
			{ errorCode: 1 },
			{ durationMs: NaN },
		]) {
			host.invoke.mockResolvedValueOnce([{ ...sample.execution, ...change }]);
			await expect(tools.listExecutions()).rejects.toThrow();
		}
		const invalid: [() => Promise<unknown>, unknown][] = [
			[tools.listTools, {}],
			[() => tools.getTool("id"), []],
			[tools.listPermissions, [{ ...sample.permission, decision: "yes" }]],
			[() => tools.listRecipes(), [{ ...sample.summary, stepCount: 1.1 }]],
			[tools.getToolDependencyGraph, { nodes: [], edges: [{ from: 1, to: "ok" }] }],
			[
				tools.getToolDependencyGraph,
				{ nodes: [{ id: "a", name: "A", category: "bad" }], edges: [] },
			],
			[tools.discoverMcpTools, -1],
			[() => tools.reloadTools(), "2"],
			[() => tools.importToolBundle("a"), Number.MAX_SAFE_INTEGER + 1],
			[() => tools.exportToolBundle(undefined, "a"), {}],
			[tools.generateAllDocumentation, null],
			[() => tools.generateToolDocumentation("t"), []],
			[() => tools.setPermission("t", "ask"), true],
		];
		for (const [call, result] of invalid) {
			host.invoke.mockResolvedValueOnce(result);
			await expect(call()).rejects.toThrow();
		}
		host.invoke.mockResolvedValueOnce(null);
		await expect(tools.setPermission("t", "ask")).resolves.toBeUndefined();
	});

	it("keeps preview reads empty and rejects writes", async () => {
		host.active = false;
		expect(await tools.listTools()).toEqual([]);
		expect(await tools.getTool("id")).toBeNull();
		expect(await tools.getToolDependencyGraph()).toEqual({ nodes: [], edges: [] });
		await expect(tools.executeRecipe("id", {}, "A")).rejects.toThrow("浏览器预览");
		expect(host.invoke).not.toHaveBeenCalled();
	});
});
