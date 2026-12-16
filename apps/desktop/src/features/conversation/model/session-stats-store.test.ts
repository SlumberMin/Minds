import { expect, it, vi } from "vitest";
import { type SessionStatsDto, sessionStats } from "../../../bridge";
import { deferred } from "./conversation-store.fixture";
import { useSessionStatsStore } from "./session-stats-store";

vi.mock("../../../bridge", () => ({ isTauriHost: true, sessionStats: vi.fn() }));

it("does not apply a stale statistics failure to a later visit to the same id", async () => {
	const old = deferred<SessionStatsDto>();
	const recent = deferred<SessionStatsDto>();
	vi.mocked(sessionStats)
		.mockReturnValueOnce(old.promise)
		.mockReturnValueOnce(recent.promise)
		.mockReturnValueOnce(recent.promise);
	const stats = useSessionStatsStore.getState;
	const a = stats().load("A");
	const b = stats().load("B");
	const back = stats().load("A");
	old.reject(new Error("stale"));
	await a;
	expect(stats()).toMatchObject({ sessionId: "A", failed: false, loading: true });
	recent.reject(new Error("current"));
	await Promise.all([b, back]);
	expect(stats()).toMatchObject({ sessionId: "A", failed: true, loading: false });
});
