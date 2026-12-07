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
import type { ApprovalMode } from "../../setup/model/wizard-state";
import { savedApprovalMode } from "../../setup/model/wizard-store";
import {
	demoEventScript,
	interactionsEventScript,
	loginEventScript,
	markdownEventScript,
} from "./demo-script";

let cached: RuntimePort | null = null;
let cachedRuntimeId: string | null = null;

function selectedScript(): unknown {
	if (typeof window === "undefined") return demoEventScript;
	const requested = new URLSearchParams(window.location.search).get("script");
	if (requested === "interactions") return interactionsEventScript;
	if (requested === "markdown") return markdownEventScript;
	if (requested === "login") return loginEventScript;
	return demoEventScript;
}

export function getRuntimePort(): RuntimePort {
	if (cached) return cached;
	const script = parseEventScript(selectedScript());
	cachedRuntimeId = script.runtime.id;
	// Minds' own approval choice is mapped onto the runtime's mode at the
	// boundary; the mapping lives in `approvalModeFor`.
	cached = isTauriHost
		? new TauriRuntimePort(script, approvalModeFor(savedApprovalMode()))
		: createReplayPort([script]);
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

/**
 * Minds' approval choice → the runtime's `--approval-mode` value.
 *
 * The two vocabularies differ on purpose: Minds' "read-only" has no runtime
 * equivalent (OMP has no deny-everything mode), so it maps to `always-ask` and
 * the UI still refuses writes itself. Documented in ADR-0007.
 */
export function approvalModeFor(mode: ApprovalMode): string {
	switch (mode) {
		case "yolo":
			return "yolo";
		case "read-only":
		case "ask-before-write":
			return "always-ask";
	}
}
