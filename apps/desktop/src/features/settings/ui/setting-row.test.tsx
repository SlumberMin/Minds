import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SettingEntry } from "../../../bridge";
import { numberIssue, settingSummary } from "../model/setting-editor";
import { SettingRow } from "./setting-row";

const save = vi.hoisted(() => vi.fn<(key: string, value: string) => Promise<void>>());
vi.mock("../../../bridge", () => ({ setSetting: save }));
Reflect.set(globalThis, "IS_REACT_ACT_ENVIRONMENT", true);
let container: HTMLElement;
let root: Root;
const changed = vi.fn();
const threshold: SettingEntry = {
	key: "compaction.thresholdPercent",
	kind: "number",
	value: -1,
	source: null,
	description: "threshold",
	choices: null,
};

async function render(entry: SettingEntry, advanced = false) {
	await act(async () =>
		root.render(
			<SettingRow entry={entry} onChanged={changed} onError={vi.fn()} advanced={advanced} />,
		),
	);
}

async function click(selector: string) {
	const button = container.querySelector<HTMLButtonElement>(selector);
	if (!button) throw Error(selector);
	await act(async () => button.click());
}

describe("everyday settings", () => {
	beforeEach(() => {
		vi.clearAllMocks();
		container = document.createElement("ul");
		document.body.appendChild(container);
		root = createRoot(container);
	});
	afterEach(async () => {
		await act(async () => root.unmount());
		container.remove();
	});
	it("reads defaults without exposing flags or unused save buttons", async () => {
		await render(threshold);
		expect(container.textContent).toContain("自动");
		expect(container.textContent).not.toContain("-1");
		expect(container.textContent).not.toContain(threshold.key);
		expect(container.querySelector("[type=submit]")).toBeNull();
		await render(threshold, true);
		expect(container.textContent).toContain(threshold.key);
	});
	it("writes the automatic threshold only on explicit selection", async () => {
		await render({ ...threshold, value: 85 });
		await click("button.preference-value");
		expect(save).not.toHaveBeenCalled();
		await click("form button:last-of-type");
		expect(save).toHaveBeenCalledWith(threshold.key, "-1");
		expect(changed).toHaveBeenCalledWith({ ...threshold, source: "user" });
	});
	it("maps thinking choices to readable names, preserving the engine value and unknown levels", async () => {
		await render({ ...threshold, key: "defaultThinkingLevel", kind: "enum", value: "high" });
		const select = container.querySelector("select");
		if (!select) throw Error("Missing selector");
		expect(select.value).toBe("high");
		expect(select.selectedOptions.item(0)?.textContent).toBe("高");
		await act(async () => {
			select.value = "auto";
			select.dispatchEvent(new Event("change", { bubbles: true }));
		});
		expect(save).toHaveBeenCalledWith("defaultThinkingLevel", "auto");
		await render({
			...threshold,
			key: "defaultThinkingLevel",
			kind: "enum",
			value: "future",
			choices: ["auto", "low"],
		});
		expect(select.value).toBe("future");
	});
	it("identifies each switch and keeps the previous value when writing fails", async () => {
		save.mockRejectedValueOnce(new Error("暂时无法保存"));
		await render({ ...threshold, key: "compaction.enabled", kind: "boolean", value: true });
		await click('[role="switch"][aria-label="自动整理长对话"]');
		expect(container.querySelector('[role="switch"]')?.getAttribute("aria-checked")).toBe("true");
		expect(container.querySelector('[role="alert"]')?.textContent).toBe("暂时无法保存");
		expect(changed).not.toHaveBeenCalled();
	});
	it("keeps number input within the actual option range", () => {
		for (const text of ["", "0", "-2", "100", "NaN", "Infinity"])
			expect(numberIssue(threshold.key, text)).toBeTruthy();
		expect(numberIssue(threshold.key, "90")).toBeNull();
		expect(numberIssue("read.defaultLimit", "0")).toBeTruthy();
		expect(numberIssue("retry.maxRetries", "2.5")).toBeTruthy();
		expect(settingSummary({ ...threshold, key: "tools.maxTimeout", value: 0 })).toBe("不限制");
	});
});
