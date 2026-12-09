import { describe, expect, it } from "vitest";
import { clampMenu } from "./context-menu";

const VIEW = { width: 800, height: 600 };
const SIZE = { width: 160, height: 100 };

describe("context menu placement", () => {
	it("keeps a menu where it was opened when it fits", () => {
		expect(clampMenu(100, 100, SIZE, VIEW)).toEqual({ x: 100, y: 100 });
	});

	it("pulls a menu opened near an edge back on screen", () => {
		expect(clampMenu(790, 590, SIZE, VIEW)).toEqual({ x: 636, y: 496 });
		expect(clampMenu(-10, -10, SIZE, VIEW)).toEqual({ x: 4, y: 4 });
	});
});
