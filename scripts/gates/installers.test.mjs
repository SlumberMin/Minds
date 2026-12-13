import { expect, test } from "bun:test";
import {
	copyFileSync,
	mkdirSync,
	mkdtempDisposableSync,
	readdirSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { collectInstallers, inspectInstallers, verifyRelease } from "../check-installers.mjs";

const windows = "x86_64-pc-windows-msvc";
const linux = "x86_64-unknown-linux-gnu";
const mac = "aarch64-apple-darwin";
const version = "0.2.0";
const candidate = { tag: "v0.2.0", sha: "a".repeat(40) };
const msi = "Minds_0.2.0_x64_en-US.msi";
const nsis = "Minds_0.2.0_x64-setup.exe";
const containers = {
	msi: Buffer.from("d0cf11e0a1b11ae1", "hex"),
	nsis: "MZabc",
	deb: "!<arch>\ndebian-binary",
	appimage: "\x7fELF1234AI\x02",
	dmg: Buffer.concat([Buffer.from("UDIFkoly"), Buffer.alloc(508)]),
};

function fixture(root, dir, name, content = containers[dir] ?? "other") {
	mkdirSync(join(root, dir), { recursive: true });
	writeFileSync(join(root, dir, name), content);
}

function stage(root) {
	fixture(root, "msi", msi);
	fixture(root, "nsis", nsis);
	fixture(root, "deb", "minds_0.2.0_amd64.deb");
	fixture(root, "appimage", "linuxdeploy-x86_64.AppImage");
	fixture(root, "appimage", "Minds_0.2.0_amd64.AppImage");
	fixture(root, "dmg", "Minds_0.2.0_aarch64.dmg");
	const merged = join(root, "merged");
	mkdirSync(merged);
	for (const target of [windows, mac, linux]) {
		const assets = join(root, target);
		const manifest = collectInstallers(root, assets, target, version, candidate);
		expect(manifest).toMatch(/^[a-f0-9]{64} {2}[Mm]inds_/m);
		for (const file of readdirSync(assets)) copyFileSync(join(assets, file), join(merged, file));
	}
	return merged;
}

test("one installer per format, five installers and three manifests after download", () => {
	using temp = mkdtempDisposableSync(join(tmpdir(), "minds-assets-"));
	const merged = stage(temp.path);
	expect(verifyRelease(merged, version, candidate)).toBe(8);
	expect(readdirSync(merged)).not.toContain("linuxdeploy-x86_64.AppImage");
});

test("a manifest or an unrelated exe cannot stand in for an installer", () => {
	using temp = mkdtempDisposableSync(join(tmpdir(), "minds-assets-"));
	const root = temp.path;
	fixture(root, "msi", msi);
	fixture(root, "nsis", "manifest.txt");
	fixture(root, "stale/nsis", nsis);
	const inspect = () => inspectInstallers(root, windows, version);
	expect(inspect).toThrow("exactly one .exe");
	fixture(root, "nsis", "glass-broker.exe");
	expect(inspect).toThrow("unexpected installer");
	fixture(root, "nsis", nsis);
	expect(inspect).toThrow("got 2");
});

test("empty, outdated and duplicate installers fail closed", () => {
	using temp = mkdtempDisposableSync(join(tmpdir(), "minds-assets-"));
	const root = temp.path;
	const inspect = () => inspectInstallers(root, mac, version);
	fixture(root, "dmg", "Minds_0.2.0_aarch64.dmg", "");
	expect(inspect).toThrow("empty installer");
	fixture(root, "dmg", "Minds_0.2.0_aarch64.dmg", "renamed text file");
	expect(inspect).toThrow("Invalid dmg container");
	fixture(root, "dmg", "Minds_0.2.0_aarch64.dmg");
	expect(() => inspectInstallers(root, mac, "0.1.3")).toThrow("unexpected installer");
	fixture(root, "dmg", "Minds_0.1.3_aarch64.dmg");
	expect(inspect).toThrow("got 2");
	expect(() => inspectInstallers(root, "other", version)).toThrow("Unsupported target");
});

test("the draft requires all platforms, matching tag, commit and downloaded bytes", () => {
	using temp = mkdtempDisposableSync(join(tmpdir(), "minds-assets-"));
	expect(() => verifyRelease(temp.path, version, candidate)).toThrow();
	const merged = stage(temp.path);
	for (const other of [{ tag: "v0.1.3" }, { sha: "b".repeat(40) }]) {
		expect(() => verifyRelease(merged, version, { ...candidate, ...other })).toThrow("mismatch");
	}
	writeFileSync(join(merged, nsis), "MZchanged");
	expect(() => verifyRelease(merged, version, candidate)).toThrow("SHA-256 mismatch");
	writeFileSync(join(merged, nsis), containers.nsis);
	writeFileSync(join(merged, "extra.txt"), "extra");
	expect(() => verifyRelease(merged, version, candidate)).toThrow("Unexpected release asset");
});
