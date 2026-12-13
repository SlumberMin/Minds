#!/usr/bin/env node
import { createHash } from "node:crypto";
import {
	copyFileSync,
	lstatSync,
	mkdirSync,
	readdirSync,
	readFileSync,
	writeFileSync,
} from "node:fs";
import { join } from "node:path";

const TARGETS = new Map([
	[
		"x86_64-pc-windows-msvc",
		[
			["msi", ".msi", /^x64_[a-zA-Z-]+\.msi$/],
			["nsis", ".exe", /^x64-setup\.exe$/],
		],
	],
	["aarch64-apple-darwin", [["dmg", ".dmg", /^aarch64\.dmg$/]]],
	[
		"x86_64-unknown-linux-gnu",
		[
			["deb", ".deb", /^amd64\.deb$/],
			["appimage", ".AppImage", /^amd64\.AppImage$/],
		],
	],
]);

// Check the container as well as the filename. Tauri's DMGs use the UDIF
// trailer, and AppImages include the AI marker in the ELF header.
function matchesFormat(format, bytes) {
	switch (format) {
		case "msi":
			return bytes.toString("hex", 0, 8) === "d0cf11e0a1b11ae1";
		case "nsis":
			return bytes.toString("latin1", 0, 2) === "MZ";
		case "dmg":
			return bytes.length >= 512 && bytes.subarray(-512, -508).toString("latin1") === "koly";
		case "deb":
			return bytes.toString("latin1", 0, 8) === "!<arch>\n";
		case "appimage":
			return (
				bytes.toString("latin1", 0, 4) === "\x7fELF" && bytes.toString("latin1", 8, 10) === "AI"
			);
		default:
			return false;
	}
}

// Read only the requested profile's Tauri output. A stale binary in target/,
// a linuxdeploy helper or a manifest alone must never satisfy the gate.
export function inspectInstallers(root, target, version, flat = false) {
	const formats = TARGETS.get(target);
	if (!formats) throw new Error(`Unsupported target: ${target}`);
	const prefix = `minds_${version}_`.toLowerCase();
	return formats.map(([dir, extension, suffix]) => {
		const folder = flat ? root : join(root, dir);
		const names = readdirSync(folder).filter(
			(name) => name.endsWith(extension) && (extension !== ".AppImage" || /^minds/i.test(name)),
		);
		if (names.length !== 1) {
			throw new Error(
				`${target}: expected exactly one ${extension} installer, got ${names.length}`,
			);
		}
		const [name] = names;
		if (!name.toLowerCase().startsWith(prefix) || !suffix.test(name.slice(prefix.length))) {
			throw new Error(`${target}: unexpected installer for Minds ${version}: ${name}`);
		}
		const path = join(folder, name);
		const stat = lstatSync(path);
		if (!stat.isFile() || stat.size === 0) throw new Error(`Missing or empty installer: ${path}`);
		const bytes = readFileSync(path);
		if (!matchesFormat(dir, bytes)) throw new Error(`Invalid ${dir} container: ${name}`);
		const digest = createHash("sha256").update(bytes).digest("hex");
		return { name, path, digest };
	});
}

function checksums(files) {
	return files.map(({ digest, name }) => `${digest}  ${name}\n`).join("");
}

function manifest(target, files, { tag, sha }) {
	if (!/^v[\w.+-]+$/.test(tag) || !/^[a-f0-9]{40}$/.test(sha)) {
		throw new Error("Expected release tag and full commit SHA");
	}
	return `ref=${tag}\nsha=${sha}\ntarget=${target}\n${checksums(files)}`;
}

export function collectInstallers(bundle, dest, target, version, candidate) {
	const files = inspectInstallers(bundle, target, version);
	const contents = manifest(target, files, candidate);
	mkdirSync(dest);
	for (const { name, path } of files) copyFileSync(path, join(dest, name));
	writeFileSync(join(dest, `manifest-${target}.txt`), contents);
	return contents;
}

// Regenerate from downloaded bytes and trusted workflow inputs. Never use
// paths, digests, tag or SHA supplied by a downloaded manifest as authority.
export function verifyRelease(dir, version, candidate) {
	const expected = new Set();
	for (const target of TARGETS.keys()) {
		const files = inspectInstallers(dir, target, version, true);
		const name = `manifest-${target}.txt`;
		if (readFileSync(join(dir, name), "utf8") !== manifest(target, files, candidate)) {
			throw new Error(`Manifest or SHA-256 mismatch: ${target}`);
		}
		expected.add(name);
		for (const file of files) expected.add(file.name);
	}
	for (const name of readdirSync(dir)) {
		if (!expected.has(name)) throw new Error(`Unexpected release asset: ${name}`);
	}
	return expected.size;
}

if (import.meta.main ?? import.meta.filename === process.argv[1]) {
	const { version } = JSON.parse(readFileSync("package.json", "utf8"));
	if (typeof version !== "string" || !version) throw new Error("Missing package version");
	const candidate = { tag: process.env.RELEASE_REF, sha: process.env.CANDIDATE_SHA };
	const [mode, target, bundle] = process.argv.slice(2);
	if (mode === "check") {
		console.log(checksums(inspectInstallers(bundle, target, version)));
	} else if (mode === "collect") {
		console.log(collectInstallers(bundle, "artifacts", target, version, candidate));
	} else if (mode === "verify") {
		console.log(`Verified ${verifyRelease("artifacts", version, candidate)} release assets`);
	} else {
		throw new Error("Expected check <target> <bundle>, collect <target> <bundle>, or verify");
	}
}
