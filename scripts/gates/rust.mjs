import { execFileSync, spawnSync } from "node:child_process";
import { relative, sep } from "node:path";

// Formatting and the manifest boundary checks must see the same workspace,
// including new members, target-specific deps and renamed packages.
export function firstPartyPackages(metadata) {
	const { workspace_root: root, workspace_members: members, packages } = metadata;
	if (typeof root !== "string" || !Array.isArray(members) || !Array.isArray(packages)) {
		throw new Error("Invalid cargo metadata");
	}
	const byId = new Map(packages.map((pkg) => [pkg.id, pkg]));
	const result = [];
	for (const id of members) {
		const pkg = byId.get(id);
		if (
			typeof pkg?.name !== "string" ||
			typeof pkg.manifest_path !== "string" ||
			!Array.isArray(pkg.dependencies) ||
			pkg.dependencies.some((dep) => typeof dep.name !== "string")
		) {
			throw new Error(`Invalid workspace member: ${id}`);
		}
		const manifest = relative(root, pkg.manifest_path).split(sep).join("/");
		if (!manifest.startsWith("crates/vendor/")) {
			result.push({ name: pkg.name, manifest, dependencies: pkg.dependencies });
		}
	}
	if (result.length === 0) throw new Error("No first-party packages in cargo metadata");
	return result;
}

export function workspacePackages(root) {
	const output = execFileSync(
		"cargo",
		["metadata", "--locked", "--no-deps", "--format-version", "1"],
		{
			cwd: root,
			encoding: "utf8",
		},
	);
	return firstPartyPackages(JSON.parse(output));
}

export function formatArgs(packages, check) {
	const args = packages.flatMap(({ name }) => ["--package", name]);
	if (!args.length) throw new Error("Refusing an unscoped cargo fmt");
	return ["fmt", ...args, ...(check ? ["--check"] : [])];
}

function run(command, args) {
	const { status, error } = spawnSync(command, args, { stdio: "inherit" });
	if (error) throw error;
	process.exitCode = status ?? 1;
}

export function prepareBroker(platform, execute) {
	// Even debug/test builds read the resource at target/release/glass-broker.exe.
	if (platform === "win32") execute("bun", ["run", "build:glass-broker"]);
}

if (import.meta.main ?? import.meta.filename === process.argv[1]) {
	const [task, flag, ...extra] = process.argv.slice(2);
	if (task === "fmt" && (!flag || flag === "--check") && !extra.length) {
		const packages = workspacePackages(process.cwd());
		console.log(`rustfmt: ${packages.length} first-party packages`);
		run("cargo", formatArgs(packages, flag === "--check"));
	} else if (task === "broker" && !flag) {
		prepareBroker(process.platform, run);
	} else {
		throw new Error("Expected fmt [--check] or broker");
	}
}
