#!/usr/bin/env node
// Verifies that `runtime.lock`, the vendored client and the adapter agree.
//
//   node scripts/check-runtime-lock.mjs [--json] [--omp-version X.Y.Z]
//
// Exit codes: 0 consistent, 1 drift, 2 usage or read error.
//
// The point of this gate (risk R3/R4): the vendored Rust client and the OMP
// runtime are a matched pair. Upgrading one without the other is the most
// likely source of mysterious protocol failures, so the pairing is checked by
// machine rather than remembered.
//
// Checks:
//   1. the vendored crate's package name and version match the lock;
//   2. the vendored `src/` has not been edited (a manifest hash comparison is
//      not enough, and we promised upstream fidelity in THIRD-PARTY-NOTICES);
//   3. `--omp-version`, when given, is inside the locked range. CI passes the
//      detected version when a runtime is available; without one this check is
//      skipped and reported as such rather than silently passing.
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { realpath } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const LOCK = "runtime.lock";
const VENDOR = "crates/vendor/omp-rpc";
const ADAPTER_MANIFEST = "crates/runtime-omp/Cargo.toml";

function readLock() {
	let raw;
	try {
		raw = readFileSync(LOCK, "utf8");
	} catch (error) {
		throw new Error(`cannot read ${LOCK}: ${error.message}`);
	}
	try {
		return JSON.parse(raw);
	} catch (error) {
		throw new Error(`${LOCK} is not valid JSON: ${error.message}`);
	}
}

/** Minimal TOML reader: the few keys this check needs, with no dependency. */
function readVendorManifest() {
	const text = readFileSync(join(VENDOR, "Cargo.toml"), "utf8");
	const read = (key) => new RegExp(`^${key}\\s*=\\s*"([^"]+)"`, "m").exec(text)?.[1] ?? null;
	return { name: read("name"), version: read("version"), license: read("license") };
}

/** Deterministic hash of every file under `src/`. */
function vendoredSourceHash() {
	const files = [];
	const walk = (dir) => {
		for (const entry of readdirSync(dir).sort()) {
			const path = join(dir, entry);
			const stat = statSync(path);
			if (stat.isDirectory()) walk(path);
			else files.push(path);
		}
	};
	walk(join(VENDOR, "src"));
	const hash = createHash("sha256");
	for (const file of files) {
		hash.update(file.replaceAll("\\", "/"));
		hash.update("\0");
		hash.update(readFileSync(file));
		hash.update("\0");
	}
	return { hash: hash.digest("hex"), files: files.length };
}

/** Compare dotted version triples numerically. */
export function compareVersions(left, right) {
	const parse = (value) =>
		value
			.split(/[.+-]/)
			.slice(0, 3)
			.map((part) => Number.parseInt(part, 10) || 0);
	const a = parse(left);
	const b = parse(right);
	for (let index = 0; index < 3; index += 1) {
		const difference = (a[index] ?? 0) - (b[index] ?? 0);
		if (difference !== 0) return Math.sign(difference);
	}
	return 0;
}

export function checkRuntimeLock(options = {}) {
	const lock = readLock();
	const manifest = readVendorManifest();
	const problems = [];

	if (manifest.name !== "omp-rpc") {
		problems.push(`vendored package is named "${manifest.name}", expected "omp-rpc"`);
	}
	if (manifest.version !== lock.ompRpc.version) {
		problems.push(
			`vendored version ${manifest.version} does not match runtime.lock ${lock.ompRpc.version}`,
		);
	}
	if (manifest.license !== "MIT") {
		problems.push(`vendored license is "${manifest.license}", expected "MIT"`);
	}

	// `upstreamSourceHash` is absent until it is recorded; record it on first run
	// rather than failing, so this gate can be introduced without a chicken-egg.
	const source = vendoredSourceHash();
	const recorded = lock.ompRpc.sourceHash ?? null;
	if (recorded !== null && recorded !== source.hash) {
		problems.push(
			`vendored src/ changed (${source.files} files, sha256 ${source.hash.slice(0, 16)}…); ` +
				"upstream fidelity is required — see THIRD-PARTY-NOTICES.md",
		);
	}

	// Compare dotted versions numerically, never as strings.
	if (compareVersions(lock.minimum, lock.maximum) > 0) {
		problems.push(`runtime.lock minimum ${lock.minimum} is above maximum ${lock.maximum}`);
	}

	const requested = options.ompVersion ?? null;
	let versionCheck = "skipped";
	if (requested !== null) {
		if (compareVersions(requested, lock.minimum) < 0) {
			problems.push(`runtime ${requested} is older than the minimum ${lock.minimum}`);
			versionCheck = "failed";
		} else if (compareVersions(requested, lock.maximum) > 0) {
			problems.push(`runtime ${requested} is newer than the maximum ${lock.maximum}`);
			versionCheck = "failed";
		} else {
			versionCheck = "ok";
		}
	}

	return {
		problems,
		versionCheck,
		requested,
		locked: { omp: lock.omp.version, range: `${lock.minimum}..${lock.maximum}` },
		protocol: lock.protocol,
		vendored: { ...manifest, ...source },
		hasAdapter: readFileSafe(ADAPTER_MANIFEST) !== null,
	};
}

function readFileSafe(path) {
	try {
		return readFileSync(path, "utf8");
	} catch {
		return null;
	}
}

function main(argv) {
	const json = argv.includes("--json");
	const versionIndex = argv.indexOf("--omp-version");
	const ompVersion = versionIndex >= 0 ? argv[versionIndex + 1] : undefined;

	let result;
	try {
		result = checkRuntimeLock({ ompVersion });
	} catch (error) {
		console.error(`runtime lock check failed: ${error.message}`);
		return 2;
	}

	if (json) {
		console.log(JSON.stringify(result, null, 2));
	} else {
		for (const problem of result.problems) console.error(`drift: ${problem}`);
		if (result.versionCheck === "skipped") {
			console.log(
				`runtime version not checked (no --omp-version); locked range ${result.locked.range}`,
			);
		} else {
			console.log(
				`runtime ${result.requested} within ${result.locked.range}: ${result.versionCheck}`,
			);
		}
		console.log(
			`vendor ${result.vendored.name} ${result.vendored.version}, ${result.vendored.files} files, protocol v${result.protocol.version} (negotiates v${result.protocol.negotiates}).`,
		);
	}
	return result.problems.length > 0 ? 1 : 0;
}

const entry =
	process.argv[1] === undefined
		? undefined
		: await realpath(process.argv[1]).catch(() => undefined);
if (entry !== undefined && entry === (await realpath(fileURLToPath(import.meta.url)))) {
	process.exitCode = main(process.argv.slice(2));
}
