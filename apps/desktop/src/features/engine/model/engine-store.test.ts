import { afterEach, describe, expect, it } from "vitest";
import type { EngineStatus } from "../../../bridge";
import { setEngineApi, useEngineStore } from "./engine-store";

function status(overrides: Partial<EngineStatus>): EngineStatus {
	return {
		state: "ready",
		path: "/usr/local/bin/omp",
		version: "19.4.6",
		source: "system-path",
		expected: "19.4.6",
		modelCount: 2,
		providerCount: 1,
		...overrides,
	};
}

function answer(value: EngineStatus | Error): void {
	const read = () => (value instanceof Error ? Promise.reject(value) : Promise.resolve(value));
	setEngineApi({ status: read, redetect: read });
}

afterEach(() => {
	setEngineApi(null);
	useEngineStore.getState().reset();
});

describe("engine store", () => {
	it("gives each host answer its own verdict", async () => {
		const cases: [EngineStatus, string][] = [
			[status({ state: "missing", path: null, version: null }), "missing"],
			[status({ state: "version-mismatch", version: "18.0.0" }), "version-mismatch"],
			[status({ modelCount: 0, providerCount: 0 }), "no-models"],
			[status({}), "ready"],
		];
		for (const [value, verdict] of cases) {
			answer(value);
			await useEngineStore.getState().check();
			expect(useEngineStore.getState().verdict).toBe(verdict);
		}
	});

	it("reports an unreadable host as unavailable with its reason", async () => {
		answer(new Error("boom"));
		await useEngineStore.getState().redetect();
		expect(useEngineStore.getState().verdict).toBe("unavailable");
		expect(useEngineStore.getState().message).toBe("boom");
	});

	it("bumps the revision on every answer so dependants re-resolve", async () => {
		answer(status({ state: "missing" }));
		const before = useEngineStore.getState().revision;
		await useEngineStore.getState().check();
		answer(status({}));
		await useEngineStore.getState().redetect();
		expect(useEngineStore.getState().revision).toBe(before + 2);
		expect(useEngineStore.getState().verdict).toBe("ready");
	});

	it("lets only the newest answer paint", async () => {
		let release: (value: EngineStatus) => void = () => {};
		const slow = new Promise<EngineStatus>((resolve) => {
			release = resolve;
		});
		setEngineApi({ status: () => slow, redetect: () => Promise.resolve(status({})) });
		const first = useEngineStore.getState().check();
		await useEngineStore.getState().redetect();
		release(status({ state: "missing" }));
		await first;
		expect(useEngineStore.getState().verdict).toBe("ready");
	});
});
