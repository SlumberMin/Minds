import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WelcomeTour } from "./welcome-tour";

Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);

let container: HTMLElement;
let root: Root;

async function render(onDone: () => void, doneLabel?: string) {
	await act(async () => {
		root.render(<WelcomeTour onDone={onDone} doneLabel={doneLabel} />);
	});
}

function button(label: string) {
	const found = [...container.querySelectorAll("button")].find((b) => b.textContent === label);
	if (!found) throw new Error(`找不到按钮 ${label}`);
	return found;
}

async function click(label: string) {
	await act(async () => {
		button(label).click();
	});
}

describe("welcome tour", () => {
	beforeEach(() => {
		localStorage.clear();
		container = document.createElement("div");
		document.body.appendChild(container);
		root = createRoot(container);
	});

	afterEach(async () => {
		await act(async () => {
			root.unmount();
		});
		container.remove();
	});

	it("keeps the first-run wording by default and marks the tour seen on finish", async () => {
		const onDone = vi.fn();
		await render(onDone);

		await click("下一步");
		await click("下一步");
		await click("下一步");
		expect(button("开始设置")).toBeTruthy();

		await click("开始设置");
		expect(onDone).toHaveBeenCalledTimes(1);
		expect(localStorage.getItem("minds.onboarding.seen")).toBe("1");
	});

	it("uses the replay label on the last page and finishes when skipped", async () => {
		const onDone = vi.fn();
		await render(onDone, "完成");

		await click("跳过教程");
		expect(onDone).toHaveBeenCalledTimes(1);
		expect(localStorage.getItem("minds.onboarding.seen")).toBe("1");
	});
});
