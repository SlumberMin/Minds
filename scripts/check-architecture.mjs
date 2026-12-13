#!/usr/bin/env node
// node scripts/check-architecture.mjs [--json] [--tighten]
// Exit codes: 0 clean, 1 violations, 2 usage or read/parse error.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, posix } from "node:path";
import { checkImports, isModule, moduleImports } from "./gates/imports.mjs";
import { workspacePackages } from "./gates/rust.mjs";

const MAX_LINES = 400;
const LIMITS = "scripts/gates/line-limits.json";
const ROOTS = [
	"apps/desktop/src",
	"apps/desktop/src-tauri",
	"packages",
	"crates",
	"eval",
	"scripts",
];
const SKIP = new Set(["node_modules", "dist", "target", ".turbo"]);
const WIRE = [
	"omp_rpc",
	"omp-rpc",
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
];

function* walk(root, dir) {
	for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
		const path = `${dir}/${entry.name}`;
		if (entry.isDirectory()) {
			if (SKIP.has(entry.name) || path === "crates/vendor" || path === "apps/desktop/src-tauri/gen")
				continue;
			yield* walk(root, path);
		} else if (entry.isFile() && (isModule(path) || /\.(?:css|rs|py)$/.test(path))) {
			yield path;
		}
	}
}

// Resolve the source exports used by this workspace without consulting
// node_modules. The gate must see the same graph in a fixture or a clean checkout.
function packageEntries(root) {
	const entries = new Map();
	const dir = join(root, "packages");
	if (!existsSync(dir)) return entries;
	for (const folder of readdirSync(dir, { withFileTypes: true })) {
		if (!folder.isDirectory() || SKIP.has(folder.name)) continue;
		const path = join(dir, folder.name, "package.json");
		if (!existsSync(path)) continue;
		const { name, exports } = JSON.parse(readFileSync(path, "utf8"));
		if (typeof name !== "string") throw new Error(`Missing package name in ${path}`);
		const paths = typeof exports === "string" ? { ".": exports } : exports;
		for (const [key, value] of Object.entries(paths ?? {})) {
			if (typeof value !== "string" || !value.startsWith("./") || key.includes("*")) continue;
			entries.set(name + key.slice(1), posix.join("packages", folder.name, value));
		}
	}
	return entries;
}

// Start at audit c01f431. A reduction must retire the old allowance in the
// same change. --tighten can only lower an existing cap or remove it.
function checkLengths(lengths, limitsPath, tighten) {
	const limits = existsSync(limitsPath) ? JSON.parse(readFileSync(limitsPath, "utf8")) : {};
	const violations = [];
	let changed = false;
	for (const [path, cap] of Object.entries(limits)) {
		if (!Number.isSafeInteger(cap) || cap <= MAX_LINES) {
			throw new Error(`Invalid line limit for ${path}`);
		}
		const lines = lengths.get(path) ?? 0;
		if (lines >= cap) continue;
		if (tighten) {
			if (lines <= MAX_LINES) delete limits[path];
			else limits[path] = lines;
			changed = true;
		} else {
			violations.push({
				path,
				rule: "stale-line-limit",
				message: `now ${lines} lines, retire the old ${cap} limit with bun run check:arch --tighten`,
			});
		}
	}
	for (const [path, lines] of lengths) {
		const cap = limits[path] ?? MAX_LINES;
		if (lines > cap) {
			violations.push({ path, rule: "file-length", message: `${lines} lines, limit is ${cap}` });
		}
	}
	if (changed) writeFileSync(limitsPath, `${JSON.stringify(limits, null, "\t")}\n`);
	return violations;
}

export function checkManifests(packages) {
	const violations = [];
	for (const { manifest: path, dependencies } of packages) {
		for (const { name } of dependencies) {
			if (name === "omp-rpc" && path !== "crates/runtime-omp/Cargo.toml") {
				violations.push({
					path,
					rule: "runtime-isolation",
					message: "only runtime-omp may depend on omp-rpc",
				});
			}
			if (path.startsWith("crates/") && (name === "tauri" || name === "minds-desktop")) {
				violations.push({
					path,
					rule: "dependency-direction",
					message: `domain crate depends on ${name}`,
				});
			}
		}
	}
	return violations;
}

function checkRuntime(path, source, rust) {
	const violations = [];
	if (rust && path.startsWith("crates/") && /\btauri\s*::/.test(source)) {
		violations.push({ path, rule: "dependency-direction", message: "domain crate uses tauri" });
	}
	if (path.startsWith("crates/runtime-omp/")) return violations;
	const tokens =
		rust || path.startsWith("apps/desktop/src/bridge/") ? WIRE : [...WIRE, "models.yml"];
	for (const token of tokens) {
		if (source.includes(token)) {
			violations.push({
				path,
				rule: "runtime-isolation",
				message: `OMP wire vocabulary "${token}" outside runtime-omp`,
			});
		}
	}
	return violations;
}

export function checkArchitecture({ root = ".", tighten = false } = {}) {
	const violations = [];
	const lengths = new Map();
	const modules = new Map();
	for (const dir of ROOTS) {
		if (!existsSync(join(root, dir))) continue;
		for (const path of walk(root, dir)) {
			const source = readFileSync(join(root, path), "utf8");
			lengths.set(path, source === "" ? 0 : source.replace(/\n$/, "").split("\n").length);
			if (path.endsWith(".rs")) {
				violations.push(...checkRuntime(path, source, true));
			} else if (
				isModule(path) &&
				(path.startsWith("apps/desktop/src/") || path.startsWith("packages/"))
			) {
				modules.set(path, moduleImports(path, source));
				violations.push(...checkRuntime(path, source, false));
			}
		}
	}
	if (!lengths.size) throw new Error("No source files found");
	if (existsSync(join(root, "Cargo.toml"))) {
		violations.push(...checkManifests(workspacePackages(root)));
	}
	violations.push(
		...checkImports(modules, packageEntries(root)),
		...checkLengths(lengths, join(root, LIMITS), tighten),
	);
	return { files: lengths.size, violations };
}

function main(argv) {
	if (argv.some((arg) => arg !== "--json" && arg !== "--tighten")) {
		console.error("Usage: node scripts/check-architecture.mjs [--json] [--tighten]");
		return 2;
	}
	let result;
	try {
		result = checkArchitecture({ tighten: argv.includes("--tighten") });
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

if (import.meta.main ?? import.meta.filename === process.argv[1]) {
	process.exitCode = main(process.argv.slice(2));
}
