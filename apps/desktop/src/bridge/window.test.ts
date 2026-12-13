import { beforeEach, expect, it, vi } from "vitest";
import { listSessions } from "./session-list";
import {
	OVERLAY_ACTION,
	OVERLAY_STATE,
	onOverlayAction,
	onOverlayState,
	publishOverlayState,
	sendOverlayAction,
} from "./window";

const host = vi.hoisted(() => ({
	active: true,
	emit: vi.fn(),
	listen:
		vi.fn<(name: string, listener: (event: { payload: unknown }) => void) => Promise<() => void>>(),
	invoke: vi.fn(),
}));

vi.mock("./host", () => ({
	get isTauriHost() {
		return host.active;
	},
}));
vi.mock("@tauri-apps/api/event", () => ({ emit: host.emit, listen: host.listen }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: host.invoke }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: vi.fn() }));

const state = { phase: "ready", title: "工作台", commands: [] };
const action = { kind: "sync" } as const;

beforeEach(() => {
	vi.resetAllMocks();
	host.active = true;
});

it("imports the shared events in browser preview without contacting the host", async () => {
	host.active = false;
	await sendOverlayAction(action);
	await publishOverlayState(state);
	expect(await onOverlayAction(vi.fn())).toBeNull();
	expect(await onOverlayState(vi.fn())).toBeNull();
	expect(host.emit).not.toHaveBeenCalled();
	expect(host.listen).not.toHaveBeenCalled();
});

it("routes both channels, checks payloads and returns the original unsubscribe functions", async () => {
	const stop = vi.fn();
	host.listen.mockResolvedValue(stop);
	const handleAction = vi.fn();
	const handleState = vi.fn();
	expect(await onOverlayAction(handleAction)).toBe(stop);
	expect(await onOverlayState(handleState)).toBe(stop);
	for (const [name, listener] of host.listen.mock.calls) {
		listener({ payload: null });
		listener({ payload: name === OVERLAY_ACTION ? action : state });
	}
	expect(handleAction).toHaveBeenCalledExactlyOnceWith(action);
	expect(handleState).toHaveBeenCalledExactlyOnceWith(state);
	await sendOverlayAction(action);
	await publishOverlayState(state);
	expect(host.emit).toHaveBeenCalledWith(OVERLAY_ACTION, action);
	expect(host.emit).toHaveBeenCalledWith(OVERLAY_STATE, state);
});

it("the lightweight session list rejects malformed rows before the overlay can use them", async () => {
	const row = { id: "s", title: "会话", timestamp: "", cwd: "", entryCount: 2, malformedLines: 0 };
	host.invoke.mockResolvedValueOnce([row]).mockResolvedValueOnce([{ ...row, id: 1 }]);
	expect(await listSessions()).toEqual([{ ...row, degraded: false }]);
	expect(host.invoke).toHaveBeenCalledWith("list_sessions");
	await expect(listSessions()).rejects.toThrow(/sessions\[0\]/);
});
