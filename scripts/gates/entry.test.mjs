import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { parseSync } from "vite";
import { moduleImports } from "./imports.mjs";

const src = "apps/desktop/src";
const read = (path) => readFileSync(`${src}/${path}`, "utf8");

test("the bridge entry marked side-effect free in Vite only forwards named exports", () => {
	const path = "bridge/index.ts";
	const { program, errors } = parseSync(path, read(path));
	expect(errors).toEqual([]);
	expect(program.body.length).toBeGreaterThan(0);
	for (const node of program.body) {
		expect(node.type).toBe("ExportNamedDeclaration");
		expect(node.source?.value).toStartWith("./");
	}
});

test("no lazy import targets the already shared Tauri events or bridge entry", () => {
	const offenders = [];
	for (const path of new Bun.Glob("**/*.{ts,tsx}").scanSync({ cwd: src })) {
		if (/\.test\.tsx?$/.test(path)) continue;
		for (const { name, kind } of moduleImports(path, read(path))) {
			if (kind !== "dynamic") continue;
			if (name === "@tauri-apps/api/event" || /\/bridge(?:\/index(?:\.ts)?)?$/.test(name)) {
				offenders.push({ path, name });
			}
		}
	}
	expect(offenders).toEqual([]);
});

test("the two windows, closed palette, message renderers and tool IPC keep lazy entry points", () => {
	for (const [path, targets] of [
		["app/main.tsx", ["./App", "../features/glass/ui/glass-overlay"]],
		[
			"app/App.tsx",
			["../features/palette/ui/command-palette", "../features/workspace/ui/workspace-view"],
		],
		[
			"features/conversation/ui/conversation-view.tsx",
			["./turn-block", "./virtualized-transcript"],
		],
		["features/tools/model/tools-store.ts", ["../api/tools-api"]],
		["features/workspace/ui/artifact-pane.tsx", ["./monaco-viewer"]],
	]) {
		const imports = moduleImports(path, read(path));
		for (const target of targets) {
			const values = imports.filter(({ kind, name }) => kind !== "type" && name === target);
			expect(values).toEqual([{ name: target, kind: "dynamic" }]);
		}
	}
});
