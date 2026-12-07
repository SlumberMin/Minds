/**
 * Chooses the runtime implementation and the demo script for the current host.
 *
 * - inside Tauri: the IPC-backed port;
 * - in a plain browser (`bun run dev:web`): the in-memory replay, so the UI is
 *   developable and testable without the desktop shell.
 *
 * `?script=interactions` in the URL switches the bundled demo timeline; it only
 * affects development builds and browser previews.
 *
 * Stores import `getRuntimePort()` / `getDemoRuntimeId()` and never construct a
 * port themselves.
 */
import type { RuntimePort } from "@minds/runtime-contract";
import { createReplayPort, parseEventScript } from "@minds/runtime-contract";
import { isTauriHost, TauriRuntimePort } from "../../../bridge";
import { demoEventScript, interactionsEventScript, markdownEventScript } from "./demo-script";

let cached: RuntimePort | null = null;
let cachedRuntimeId: string | null = null;

function selectedScript(): unknown {
	if (typeof window === "undefined") return demoEventScript;
	const requested = new URLSearchParams(window.location.search).get("script");
	if (requested === "interactions") return interactionsEventScript;
	if (requested === "markdown") return markdownEventScript;
	return demoEventScript;
}

export function getRuntimePort(): RuntimePort {
	if (cached) return cached;
	const script = parseEventScript(selectedScript());
	cachedRuntimeId = script.runtime.id;
	cached = isTauriHost ? new TauriRuntimePort(script) : createReplayPort([script]);
	return cached;
}

/** Runtime id of the script backing the current port. */
export function getDemoRuntimeId(): string {
	if (!cachedRuntimeId) getRuntimePort();
	return cachedRuntimeId ?? "synthetic:demo";
}

/** Test seam: inject a fake port. */
export function setRuntimePort(port: RuntimePort | null): void {
	cached = port;
	if (!port) cachedRuntimeId = null;
}

/** Test seam: declare the runtime id that goes with an injected port. */
export function setDemoRuntimeId(runtimeId: string | null): void {
	cachedRuntimeId = runtimeId;
}
