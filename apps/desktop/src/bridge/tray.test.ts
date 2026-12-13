import { beforeEach, expect, it, vi } from "vitest";
import { hideToTray, trayAvailable } from "./tray";

const host = vi.hoisted(() => ({ active: true, invoke: vi.fn() }));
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

it("does not contact a host from browser preview", async () => {
	host.active = false;
	expect(await trayAvailable()).toBe(false);
	expect(await hideToTray()).toBe(false);
	expect(host.invoke).not.toHaveBeenCalled();
});

it("asks only about the calling window and rejects malformed replies", async () => {
	host.invoke.mockResolvedValueOnce(true).mockResolvedValueOnce(false);
	expect(await trayAvailable()).toBe(true);
	expect(await hideToTray()).toBe(false);
	expect(host.invoke.mock.calls).toEqual([["tray_available"], ["hide_to_tray"]]);

	host.invoke.mockResolvedValueOnce("true").mockResolvedValueOnce({ hidden: true });
	await expect(trayAvailable()).rejects.toThrow(TypeError);
	await expect(hideToTray()).rejects.toThrow(TypeError);
});
