import { afterEach, describe, expect, it, vi } from "vitest";
import { FrameLoop } from "./frame-loop";

function fakeCanvas(): HTMLCanvasElement {
	const canvas = document.createElement("canvas");
	const ctx = { setTransform: vi.fn() } as unknown as CanvasRenderingContext2D;
	vi.spyOn(canvas, "getContext").mockReturnValue(ctx as never);
	return canvas;
}

describe("FrameLoop", () => {
	afterEach(() => vi.restoreAllMocks());

	it("caps the backing store at 2x DPR", () => {
		vi.spyOn(window, "devicePixelRatio", "get").mockReturnValue(3);
		const canvas = fakeCanvas();
		const loop = new FrameLoop(canvas, 100, () => {});
		expect(canvas.width).toBe(200);
		loop.destroy();
	});

	it("does not schedule frames when not animating", () => {
		const raf = vi.spyOn(window, "requestAnimationFrame");
		const loop = new FrameLoop(fakeCanvas(), 40, () => {});
		loop.configure({ fps: 30, animate: false });
		expect(raf).not.toHaveBeenCalled();
		loop.destroy();
	});

	it("cancels its frame and listeners on destroy", () => {
		const cancel = vi.spyOn(window, "cancelAnimationFrame");
		const remove = vi.spyOn(document, "removeEventListener");
		const loop = new FrameLoop(fakeCanvas(), 40, () => {});
		loop.configure({ fps: 60, animate: true });
		loop.destroy();
		expect(cancel).toHaveBeenCalled();
		expect(remove).toHaveBeenCalledWith("visibilitychange", expect.any(Function));
	});

	it("stops drawing after destroy", () => {
		const draw = vi.fn();
		const loop = new FrameLoop(fakeCanvas(), 40, draw);
		loop.destroy();
		loop.invalidate();
		expect(draw).not.toHaveBeenCalled();
	});
});
