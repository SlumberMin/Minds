/**
 * Monaco is bundled, not fetched.
 *
 * `@monaco-editor/react` defaults to downloading Monaco from a CDN, which is
 * wrong for a desktop app: it breaks offline, phones home on every launch, and
 * would fetch a different version than the one we depend on (the default is
 * 0.55.1 while this repo installs 0.58.0). This module points the loader at the
 * bundled copy, so the editor works with no network at all.
 *
 * Import and call once, before any editor mounts.
 */
import { loader } from "@monaco-editor/react";
// Only the languages Minds shows get bundled: importing the package root pulls
// in every language (and its worker), which triples the app size for editors
// nobody opens. The rich language contributions are added below.
import * as monaco from "monaco-editor/editor/editor.api.js";
import "monaco-editor/basic-languages/monaco.contribution.js";
import "monaco-editor/language/json/monaco.contribution.js";
import "monaco-editor/language/typescript/monaco.contribution.js";

let configured = false;

export function configureMonaco(): void {
	if (configured) return;
	configured = true;

	// Hand the loader the imported namespace instead of a URL: nothing is
	// fetched, and the API and the assets are guaranteed to be the same version.
	loader.config({ monaco });

	// Vite recognises only static worker URLs at the constructor. A URL built
	// by a helper would leave paths to .ts sources in the packaged app.
	self.MonacoEnvironment = {
		getWorker(_workerId: string, label: string): Worker {
			switch (label) {
				case "typescript":
				case "javascript":
					return new Worker(new URL("./workers/ts.worker.ts", import.meta.url), { type: "module" });
				case "json":
					return new Worker(new URL("./workers/json.worker.ts", import.meta.url), {
						type: "module",
					});
				default:
					return new Worker(new URL("./workers/editor.worker.ts", import.meta.url), {
						type: "module",
					});
			}
		},
	};
}

declare global {
	interface Window {
		MonacoEnvironment?: { getWorker(workerId: string, label: string): Worker };
	}
}
