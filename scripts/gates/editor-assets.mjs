// Check the packaged viewer, since the development server can serve .ts
// source paths even when a worker was never bundled.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const dir = "apps/desktop/dist/assets";
const files = readdirSync(dir);
const viewers = files.filter((name) => name.startsWith("monaco-viewer-") && name.endsWith(".js"));
if (viewers.length !== 1) throw new Error("Expected exactly one bundled Monaco viewer");
const viewer = readFileSync(join(dir, viewers[0]), "utf8");
if (viewer.includes(".worker.ts"))
	throw new Error("Editor points to an unbundled TypeScript worker");
for (const name of ["editor", "json", "ts"]) {
	const matches = files.filter(
		(file) => file.startsWith(`${name}.worker-`) && file.endsWith(".js"),
	);
	if (
		matches.length !== 1 ||
		!viewer.includes(matches[0]) ||
		!statSync(join(dir, matches[0])).size
	) {
		throw new Error(`Missing or unreferenced ${name} worker in desktop build`);
	}
}
console.log("Monaco loads three local worker bundles");
