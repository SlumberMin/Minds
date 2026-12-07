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

/**
 * Worker entry points, resolved through `new URL(..., import.meta.url)` so the
 * bundler emits them as separate chunks. `?worker` imports are not used: the
 * Rolldown-based pipeline does not resolve the subpath with a query suffix.
 */
function workerUrl(path: string): URL {
	return new URL(path, import.meta.url);
}

let configured = false;

export function configureMonaco(): void {
	if (configured) return;
	configured = true;

	// Hand the loader the imported namespace instead of a URL: nothing is
	// fetched, and the API and the assets are guaranteed to be the same version.
	loader.config({ monaco });

	// TypeScript and JSON get real workers, so diagnostics and schema support
	// work. Other languages fall back to the plain editor worker.
	const workers: Record<string, URL> = {
		typescript: workerUrl("./workers/ts.worker.ts"),
		javascript: workerUrl("./workers/ts.worker.ts"),
		json: workerUrl("./workers/json.worker.ts"),
	};

	self.MonacoEnvironment = {
		getWorker(_workerId: string, label: string): Worker {
			const url = workers[label] ?? workerUrl("./workers/editor.worker.ts");
			return new Worker(url, { type: "module" });
		},
	};
}

declare global {
	interface Window {
		MonacoEnvironment?: { getWorker(workerId: string, label: string): Worker };
	}
}
