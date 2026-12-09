/**
 * One place that knows what the engine can do, so the header, the wizard and
 * the session cannot disagree about it.
 *
 * The host answers three questions at once (found? in the locked range? any
 * model configured?), and this store turns that into a single verdict plus the
 * actions that verdict allows. Nothing else in the renderer asks the host
 * whether an engine exists.
 */
import { create } from "zustand";
import type { EngineStatus } from "../../../bridge";

/**
 * What the machine can do right now.
 *
 * `no-models` is deliberately separate from `ready`: an engine that starts and
 * then refuses every request because nothing is configured is not "ready" in any
 * sense a user cares about.
 */
export type EngineVerdict =
	| "checking"
	/** Browser preview: the bundled demo runtime needs no install. */
	| "preview"
	| "missing"
	| "version-mismatch"
	| "no-models"
	| "ready"
	/** The host could not be asked, or answered something unreadable. */
	| "unavailable";

interface EngineApi {
	status: () => Promise<EngineStatus>;
	redetect: () => Promise<EngineStatus>;
}

let injected: EngineApi | null = null;

/** Test seam: answer from a fake host instead of the desktop shell. */
export function setEngineApi(api: EngineApi | null): void {
	injected = api;
}

type Host = EngineApi | { preview: true };

async function host(): Promise<Host> {
	if (injected) return injected;
	const { isTauriHost } = await import("../../../bridge");
	if (!isTauriHost) return { preview: true };
	const { engineStatus, redetectEngine } = await import("../../../bridge");
	return { status: engineStatus, redetect: redetectEngine };
}

function verdictOf(status: EngineStatus): EngineVerdict {
	if (status.state === "missing") return "missing";
	if (status.state === "version-mismatch") return "version-mismatch";
	return status.modelCount > 0 ? "ready" : "no-models";
}

interface EngineStore {
	verdict: EngineVerdict;
	/** The host's own answer, kept so views can show version, path and counts. */
	status: EngineStatus | null;
	/** Why the host could not answer, when `verdict` is `unavailable`. */
	message: string | null;
	/** Bumped on every answer, so whatever depends on the engine re-resolves. */
	revision: number;
	/** Ask the host; it may answer from its own cache. */
	check: () => Promise<void>;
	/** Ask the host to look at the machine again first. */
	redetect: () => Promise<void>;
	/** Back to "checking", e.g. when the setup wizard starts over. */
	reset: () => void;
}

/** Only the newest answer may paint: a slow earlier one must not win. */
let ticket = 0;

export const useEngineStore = create<EngineStore>()((set) => {
	async function ask(read: (api: EngineApi) => Promise<EngineStatus>): Promise<void> {
		const mine = ++ticket;
		set({ verdict: "checking", message: null });
		try {
			const api = await host();
			if ("preview" in api) {
				if (mine === ticket) set({ verdict: "preview", status: null, message: null });
				return;
			}
			const status = await read(api);
			if (mine !== ticket) return;
			set((state) => ({
				verdict: verdictOf(status),
				status,
				message: null,
				revision: state.revision + 1,
			}));
		} catch (error) {
			if (mine !== ticket) return;
			set((state) => ({
				verdict: "unavailable",
				status: null,
				message: error instanceof Error ? error.message : String(error),
				revision: state.revision + 1,
			}));
		}
	}

	return {
		verdict: "checking",
		status: null,
		message: null,
		revision: 0,
		check: () => ask((api) => api.status()),
		redetect: () => ask((api) => api.redetect()),
		reset: () => {
			ticket++;
			set({ verdict: "checking", status: null, message: null });
		},
	};
});
