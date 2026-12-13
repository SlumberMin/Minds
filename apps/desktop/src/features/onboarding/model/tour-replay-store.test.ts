import { beforeEach, describe, expect, it } from "vitest";
import { useTourReplayStore } from "./tour-replay-store";

describe("tour replay request", () => {
	beforeEach(() => {
		useTourReplayStore.getState().clear();
	});

	it("starts with nothing pending", () => {
		expect(useTourReplayStore.getState().requested).toBe(false);
	});

	it("holds a request until the shell consumes it", () => {
		useTourReplayStore.getState().request();
		expect(useTourReplayStore.getState().requested).toBe(true);

		// A second request while one is pending changes nothing.
		useTourReplayStore.getState().request();
		expect(useTourReplayStore.getState().requested).toBe(true);

		useTourReplayStore.getState().clear();
		expect(useTourReplayStore.getState().requested).toBe(false);
	});
});
