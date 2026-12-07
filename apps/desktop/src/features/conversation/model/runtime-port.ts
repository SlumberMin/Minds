/**
 * Chooses the runtime implementation for the current host.
 *
 * - inside Tauri: the IPC-backed port;
 * - in a plain browser (`bun run dev:web`): the in-memory replay, so the UI is
 *   developable and testable without the desktop shell.
 *
 * Stores import `getRuntimePort()` and never construct a port themselves.
 */
import type { RuntimePort } from "@minds/runtime-contract";
import { createReplayPort, parseEventScript } from "@minds/runtime-contract";
import { isTauriHost, TauriRuntimePort } from "../../../bridge";
import { demoEventScript } from "./demo-script";

let cached: RuntimePort | null = null;

export function getRuntimePort(): RuntimePort {
	if (cached) return cached;
	cached = isTauriHost
		? new TauriRuntimePort(parseEventScript(demoEventScript))
		: createReplayPort([parseEventScript(demoEventScript)]);
	return cached;
}

/** Test seam: inject a fake port. */
export function setRuntimePort(port: RuntimePort | null): void {
	cached = port;
}
