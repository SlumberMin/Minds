import { expect, test } from "bun:test";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { preprocessCSS, resolveConfig } from "vite";

const entry = resolve("apps/desktop/src/styles/index.css");

test("Vite expands motion and workbench in cascade order and design lint covers their imports", async () => {
	const config = await resolveConfig({ configFile: false, envDir: false }, "build");
	const { code, deps } = await preprocessCSS(readFileSync(entry, "utf8"), entry, config);

	// Controls extend the primitives. The final opt-out covers all ink and
	// hold transitions, and the shell's current-item tint follows its layout.
	let previous = -1;
	for (const rule of [
		"@keyframes minds-enter",
		".minds-ink-fill {",
		".minds-hold {",
		".minds-ink-fill,",
		".workbench-sidebar {",
		".workbench-shell .workbench-nav-item.is-current {",
	]) {
		const index = code.indexOf(rule);
		expect(index, rule).toBeGreaterThan(previous);
		previous = index;
	}

	const report = execFileSync("node", ["scripts/design-lint-app.mjs", "--json"], {
		encoding: "utf8",
	});
	const files = JSON.parse(report).files.map((file) => resolve(file));
	for (const path of [entry, ...deps]) {
		if (!path.includes("/node_modules/")) expect(files).toContain(resolve(path));
	}
});
