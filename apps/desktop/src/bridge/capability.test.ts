import { beforeEach, describe, expect, it, vi } from "vitest";
import { capabilityInstall, capabilityVerify, parseCapabilities } from "./capability";

const invoke = vi.hoisted(() => vi.fn<(command: string, args: unknown) => Promise<unknown>>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const manifest = (id: string) => ({ id, name: id, kind: "mcp", policy: { summary: "s" } });

describe("parseCapabilities", () => {
	it("reads ready and failed entries", () => {
		const out = parseCapabilities([
			{ manifest: manifest("a"), status: { state: "ready" } },
			{ manifest: manifest("b"), status: { state: "failed", check: "live-test", reason: "429" } },
			{ manifest: manifest("c"), status: { state: "verifying", passed: ["installed"] } },
		]);
		expect(out.map((e) => e.state)).toEqual(["ready", "failed", "verifying"]);
		expect(out[1]?.failure).toBe("live-test：429");
		expect(out[2]?.passed).toEqual(["installed"]);
	});

	it("rejects unknown states", () => {
		expect(() =>
			parseCapabilities([{ manifest: manifest("a"), status: { state: "magic" } }]),
		).toThrow();
	});

	it("distinguishes catalog entries, disabled installs and unsupported renderers", () => {
		const out = parseCapabilities([
			{ manifest: manifest("a"), status: { state: "not-installed" } },
			{ manifest: manifest("b"), status: { state: "disabled" } },
			{ manifest: manifest("openui"), status: { state: "unsupported", reason: "未集成" } },
		]);
		expect(out.map((entry) => entry.state)).toEqual(["not-installed", "disabled", "unsupported"]);
		expect(out[2]?.failure).toBe("未集成");
	});

	it("rejects invalid check details and ambiguous ids", () => {
		for (const status of [
			{ state: "failed", reason: 42, check: "live-test" },
			{ state: "unsupported" },
			{ state: "verifying", passed: ["made-up"] },
		])
			expect(() => parseCapabilities([{ manifest: manifest("a"), status }])).toThrow();
		const entry = { manifest: manifest("a"), status: { state: "ready" } };
		expect(() => parseCapabilities([entry, entry])).toThrow();
	});
});

describe("capability operations", () => {
	beforeEach(() => {
		invoke.mockReset();
	});

	it("requires a pass for the requested id even on a successful list response", async () => {
		invoke.mockResolvedValueOnce([{ manifest: manifest("other"), status: { state: "ready" } }]);
		await expect(capabilityVerify("context7")).rejects.toThrow("未全部完成");
		invoke.mockResolvedValueOnce([
			{
				manifest: manifest("context7"),
				status: { state: "failed", check: "live-test", reason: "限流" },
			},
		]);
		await expect(capabilityVerify("context7")).rejects.toThrow("限流");
	});

	it("cancels before the PKCE digest completes without starting the browser", async () => {
		const install = capabilityInstall("context7", (cancel) => {
			void cancel();
		});
		await expect(install).rejects.toThrow("已取消");
		expect(invoke).not.toHaveBeenCalled();
	});

	it("sends a fresh S256 proof, cancelling only the matching request", async () => {
		let rejectInstall: (message: string) => void = () => {
			throw new Error("not started");
		};
		invoke
			.mockImplementationOnce(
				() =>
					new Promise((_, reject) => {
						rejectInstall = reject;
					}),
			)
			.mockResolvedValueOnce([]);
		let cancel: () => Promise<void> = async () => {
			throw new Error("not registered");
		};
		const install = capabilityInstall("context7", (handler) => {
			cancel = handler;
		});
		await vi.waitFor(() => expect(invoke).toHaveBeenCalledOnce());
		const args = invoke.mock.calls[0]?.[1] as {
			request: { requestId: string; verifier: string; challenge: string };
		};
		const { requestId, verifier, challenge } = args.request;
		expect(verifier).toMatch(/^[A-Za-z0-9_-]{43}$/);
		const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier));
		expect(challenge).toEqual(
			btoa(String.fromCharCode(...new Uint8Array(digest)))
				.replaceAll("+", "-")
				.replaceAll("/", "_")
				.replaceAll("=", ""),
		);
		await cancel();
		expect(invoke).toHaveBeenLastCalledWith("capability_install", {
			id: "context7",
			request: { action: "cancel", requestId },
		});
		rejectInstall("已取消");
		await expect(install).rejects.toThrow("已取消");
	});
});
