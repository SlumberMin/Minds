#!/usr/bin/env node
// Architecture boundary checks for the TypeScript side of the repo.
//
//   node scripts/check-architecture.mjs [--json]
//
// Exit codes: 0 clean, 1 violations, 2 read error.
//
// Three rules, all from docs/architecture/README.md §2 and the debt register
// (A3/A4/D1/D3):
//
//   1. **File length** — no source file over 400 lines. The reference projects
//      grew 3000-line files; the limit is what keeps "one file does one thing"
//      from eroding.
//   2. **Dependency direction** — `apps/desktop/src` may import `packages/*`;
//      a package may not import the app, and no package may import another
//      package's internals by relative path.
//   3. **Runtime isolation** — OMP wire vocabulary (`extension_ui_request`,
//      `prompt_result`, `tool_execution_start`, …) may appear only in
//      `apps/desktop/src/bridge/`, never in components, stores or packages.
//      The whole point of the adapter layer is that the renderer does not know
//      which runtime it is talking to.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { realpath } from "node:fs/promises";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

const MAX_LINES = 400;

/** Source roots to check, relative to the repo root. */
const ROOTS = ["apps/desktop/src", "packages"];

/** Extensions that count as source for these rules. */
const SOURCE_EXTENSIONS = [".ts", ".tsx"];

/** Vendored dependencies and build output are not ours to lint. */
const SKIP_DIRECTORIES = new Set(["node_modules", "dist", "target", "gen", ".turbo"]);

/** OMP wire vocabulary that must not leak past the bridge. */
const RUNTIME_WIRE_TOKENS = [
	"extension_ui_request",
	"extension_ui_response",
	"prompt_result",
	"tool_execution_start",
	"tool_execution_end",
	"tool_execution_update",
	"session_settled",
	"set_event_filter",
	"negotiate_protocol",
	"rpc_chunk",
	"assistantMessageEvent",
	"models.yml",
];

/** Directories where OMP vocabulary is allowed (the adapter boundary). */
const RUNTIME_TOKEN_ALLOWLIST = ["apps/desktop/src/bridge/"];

function* walk(dir) {
	let entries;
	try {
		entries = readdirSync(dir);
	} catch {
		return;
	}
	for (const entry of entries) {
		if (SKIP_DIRECTORIES.has(entry)) continue;
		const path = join(dir, entry);
		const stat = statSync(path);
		if (stat.isDirectory()) yield* walk(path);
		else if (SOURCE_EXTENSIONS.some((extension) => entry.endsWith(extension))) yield path;
	}
}

/** Remove comments but keep string literals intact. */
function stripComments(source) {
	return source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:])\/\/[^\n]*/g, "$1");
}

/**
 * Does `specifier` (relative to a file at `path`) climb above `packages/<name>/`?
 * Compared on normalised segments, so `../` counts exactly as many levels as it
 * has.
 */
function escapesPackage(path, specifier) {
	const packageRoot = path.split("/").slice(0, 2).join("/"); // packages/<name>
	const fromDir = path.split("/").slice(0, -1);
	for (const segment of specifier.split("/")) {
		if (segment === "..") fromDir.pop();
		else if (segment !== ".") fromDir.push(segment);
	}
	const resolved = fromDir.join("/");
	return !resolved.startsWith(`${packageRoot}/`) && resolved !== packageRoot;
}

function checkFileLength(path, source) {
	const lines = source.split("\n").length;
	if (lines <= MAX_LINES) return [];
	return [
		{
			rule: "file-length",
			path,
			message: `${lines} lines, limit is ${MAX_LINES}`,
		},
	];
}

function checkDependencyDirection(path, source) {
	const violations = [];
	const isApp = path.startsWith("apps/");
	const isPackage = path.startsWith("packages/");
	// Comment-stripped, not `codeOnly`: that helper erases string literals, and
	// an import path lives inside one.
	const code = stripComments(source);

	for (const match of code.matchAll(/(?:from|import)\s*\(?\s*["']([^"']+)["']/g)) {
		const specifier = match[1];
		if (!specifier) continue;

		if (isPackage) {
			// A relative path that climbs out of this package is a layer violation.
			if (specifier.startsWith("../") && escapesPackage(path, specifier)) {
				violations.push({
					rule: "dependency-direction",
					path,
					message: `package imports outside itself: ${specifier}`,
				});
				continue;
			}
			if (specifier.startsWith("apps/") || specifier.includes("apps/desktop")) {
				violations.push({
					rule: "dependency-direction",
					path,
					message: `package imports the app: ${specifier}`,
				});
				continue;
			}
			const sibling = /^@minds\/([^/]+)/.exec(specifier);
			if (sibling && specifier.includes("/src/")) {
				violations.push({
					rule: "dependency-direction",
					path,
					message: `deep import into another package: ${specifier}`,
				});
			}
		}

		if (isApp && specifier.startsWith("../") && specifier.includes("apps/")) {
			violations.push({
				rule: "dependency-direction",
				path,
				message: `app imports another app: ${specifier}`,
			});
		}
	}
	return violations;
}

function checkRuntimeIsolation(path, source) {
	const normalised = path.split(sep).join("/");
	if (RUNTIME_TOKEN_ALLOWLIST.some((prefix) => normalised.startsWith(prefix))) return [];
	// Matched on the raw source: wire names almost always appear inside string
	// literals (object keys, comparisons), which `codeOnly` would erase.
	const violations = [];
	for (const token of RUNTIME_WIRE_TOKENS) {
		if (source.includes(token)) {
			violations.push({
				rule: "runtime-isolation",
				path,
				message: `OMP wire vocabulary "${token}" outside the bridge`,
			});
		}
	}
	return violations;
}

export function checkArchitecture(options = {}) {
	const root = options.root ?? ".";
	const violations = [];
	let files = 0;

	for (const sourceRoot of ROOTS) {
		for (const path of walk(join(root, sourceRoot))) {
			files += 1;
			const source = readFileSync(path, "utf8");
			const display = relative(root, path).split(sep).join("/");
			violations.push(
				...checkFileLength(display, source),
				...checkDependencyDirection(display, source),
				...checkRuntimeIsolation(display, source),
			);
		}
	}

	return { files, violations };
}

function main(argv) {
	if (RUNTIME_TOKEN_ALLOWLIST.length === 0) {
		console.error("allowlist must not be empty");
		return 2;
	}
	let result;
	try {
		result = checkArchitecture({ root: process.cwd() });
	} catch (error) {
		console.error(`architecture check failed: ${error.message}`);
		return 2;
	}
	if (argv.includes("--json")) {
		console.log(JSON.stringify(result, null, 2));
	} else {
		for (const violation of result.violations) {
			console.log(`${violation.path}: ${violation.rule}: ${violation.message}`);
		}
		console.log(`${result.violations.length} violation(s) across ${result.files} file(s).`);
	}
	return result.violations.length > 0 ? 1 : 0;
}

const entry =
	process.argv[1] === undefined
		? undefined
		: await realpath(process.argv[1]).catch(() => undefined);
if (entry !== undefined && entry === (await realpath(fileURLToPath(import.meta.url)))) {
	process.exitCode = main(process.argv.slice(2));
}
