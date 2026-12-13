import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { firstPartyPackages, formatArgs, prepareBroker, workspacePackages } from "./rust.mjs";

const { scripts } = JSON.parse(readFileSync("package.json", "utf8"));
const ci = Bun.YAML.parse(readFileSync(".github/workflows/ci.yml", "utf8"));
const release = Bun.YAML.parse(readFileSync(".github/workflows/release.yml", "utf8"));
const expression = (key) => `\${{ ${key} }}`;

test("rustfmt includes new workspace members, excludes vendor by path, and never falls back to --all", () => {
	const root = resolve(".");
	const member = (name, dir) => ({
		id: name,
		name,
		manifest_path: resolve(root, dir, "Cargo.toml"),
		dependencies: [],
	});
	const metadata = {
		workspace_root: root,
		workspace_members: ["new", "other-vendor", "desktop"],
		packages: [
			member("new", "crates/new"),
			member("other-vendor", "crates/vendor/other"),
			member("desktop", "apps/desktop/src-tauri"),
			member("unrelated", "other"),
		],
	};
	const packages = firstPartyPackages(metadata);
	expect(formatArgs(packages, true)).toEqual([
		"fmt",
		"--package",
		"new",
		"--package",
		"desktop",
		"--check",
	]);
	expect(formatArgs(packages, false)).toEqual(["fmt", "--package", "new", "--package", "desktop"]);
	expect(() => formatArgs([], true)).toThrow();
	expect(() => firstPartyPackages({ ...metadata, packages: [] })).toThrow();
	expect(() => firstPartyPackages({ ...metadata, workspace_members: ["other-vendor"] })).toThrow();
});

test("the actual workspace covers desktop, capability and eval but skips the vendored client", () => {
	const names = workspacePackages(".").map(({ name }) => name);
	for (const pkg of ["minds-desktop", "minds-capability", "minds-eval-runner"])
		expect(names).toContain(pkg);
	expect(names).not.toContain("omp-rpc");
});

test("clean Windows always builds the release broker, even before debug checks", () => {
	const calls = [];
	const run = (command, args) => calls.push([command, ...args]);
	for (const platform of ["linux", "darwin", "win32"]) prepareBroker(platform, run);
	expect(calls).toEqual([["bun", "run", "build:glass-broker"]]);
	const config = JSON.parse(readFileSync("apps/desktop/src-tauri/tauri.windows.conf.json", "utf8"));
	expect(config.bundle.resources["../../../target/release/glass-broker.exe"]).toBe(
		"glass-broker.exe",
	);
});

test("the three CI platforms use local gates before both smoke and candidate packaging", () => {
	const { steps, strategy } = ci.jobs.verify;
	expect(strategy.matrix.include.map(({ bundles }) => bundles).sort()).toEqual([
		"deb,appimage",
		"dmg",
		"msi,nsis",
	]);
	const gates = steps.findIndex(({ run }) => run === "bun run check:all");
	expect(gates).toBeGreaterThan(0);
	const bundles = steps.filter(({ run }) => run?.includes("tauri build"));
	expect(bundles).toHaveLength(2);
	for (const step of bundles) {
		expect(steps.indexOf(step)).toBeGreaterThan(gates);
		expect(step.run).toContain("node scripts/check-installers.mjs");
	}
	expect(scripts.check).toContain("bun run check:clip");
	expect(scripts.check).toContain("bun run test:gates");
	expect(scripts.check).toContain("bun run check:arch");
	expect(scripts["check:all"]).toMatch(
		/bun run check && bun run build .*check:rust .*test:rust .*custom-protocol/,
	);
	expect(scripts["check:rust"]).toMatch(
		/--check .*broker .*cargo clippy .*--workspace --all-targets -- -D warnings/,
	);
	expect(scripts["test:rust"]).toMatch(/broker .*cargo test .*--workspace$/);
	expect(scripts["build:glass-broker"]).toContain("--release -p minds-glass-broker");
	expect(scripts["package:win"]).toMatch(/build:glass-broker .*tauri build .*check-installers/);
});

test("the draft depends on checks of the resolved tag SHA and revalidates downloaded assets", () => {
	const { candidate, verify, publish } = release.jobs;
	expect(candidate.steps[0].with.ref).toBe(`refs/tags/${expression("env.RELEASE_REF")}`);
	expect(verify.needs).toBe("candidate");
	expect(verify.uses).toBe("./.github/workflows/ci.yml");
	expect(verify.with.candidate_sha).toBe(expression("needs.candidate.outputs.sha"));
	expect(ci.jobs.verify.env.CANDIDATE_SHA).toContain("inputs.candidate_sha");
	expect(ci.jobs.verify.steps[0].with.ref).toBe(expression("env.CANDIDATE_SHA"));
	expect(publish.needs).toEqual(["candidate", "verify"]);
	const validation = publish.steps.findIndex(({ run }) =>
		run?.includes("check-installers.mjs verify"),
	);
	const draft = publish.steps.findIndex(({ uses }) =>
		uses?.startsWith("softprops/action-gh-release@"),
	);
	expect(validation).toBeGreaterThan(0);
	expect(publish.steps[validation].run).toContain("FETCH_HEAD^{commit}");
	expect(draft).toBeGreaterThan(validation);
	expect(publish.steps[draft].with).toMatchObject({
		draft: true,
		fail_on_unmatched_files: true,
		target_commitish: expression("env.CANDIDATE_SHA"),
	});
	expect(publish.env.CANDIDATE_SHA).toBe(verify.with.candidate_sha);
});
