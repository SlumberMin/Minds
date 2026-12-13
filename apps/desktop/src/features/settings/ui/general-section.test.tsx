import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useTourReplayStore } from "../../onboarding/model/tour-replay-store";
import { GeneralSection } from "./general-section";

const invoke = vi.hoisted(() => vi.fn<(command: string, args?: unknown) => Promise<unknown>>());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLElement;
let root: Root;

describe("general settings tour replay", () => {
	beforeEach(async () => {
		invoke.mockResolvedValue([]);
		useTourReplayStore.getState().clear();
		container = document.createElement("div");
		document.body.appendChild(container);
		root = createRoot(container);
		await act(async () => {
			root.render(<GeneralSection />);
		});
	});

	afterEach(async () => {
		await act(async () => {
			root.unmount();
		});
		container.remove();
		useTourReplayStore.getState().clear();
	});

	it("offers to watch the first-run tour again without changing settings", () => {
		expect(container.textContent).toContain("重新查看不会改动你的设置");
		const found = [...container.querySelectorAll("button")].find(
			(b) => b.textContent === "重新查看教程",
		);
		expect(found).toBeTruthy();
	});

	it("requests a replay when the button is clicked", async () => {
		const found = [...container.querySelectorAll("button")].find(
			(b) => b.textContent === "重新查看教程",
		);
		if (!found) throw new Error("找不到按钮 重新查看教程");

		await act(async () => {
			found.click();
		});
		expect(useTourReplayStore.getState().requested).toBe(true);
	});
});
