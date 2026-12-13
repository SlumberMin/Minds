import { expect, test } from "bun:test";
import { mkdirSync, mkdtempDisposableSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { checkArchitecture, checkManifests } from "../check-architecture.mjs";
import { checkImports, moduleImports } from "./imports.mjs";

function put(root, path, content) {
	const file = join(root, path);
	mkdirSync(dirname(file), { recursive: true });
	writeFileSync(file, content);
}

const app = "apps/desktop/src/";

test("checks all API import forms outside bridge, including types, re-exports and lazy imports", () => {
	const api = "@tauri-apps/api";
	const source = [
		`// import "${api}/ignored";`,
		`const sample = 'import "${api}/ignored"';`,
		`import { invoke as call } from "${api}/core";`,
		`import type { X } from "${api}";`,
		`export * from "${api}/event";`,
		`export type { Y } from "${api}/webview";`,
		`import "${api}/window";`,
		`const p = import(/* lazy */ "${api}/app");`,
		`const viaAssertion = import("${api}/event" as const);`,
		`const q = import(\`${api}/\${part}\`);`,
		`type T = import("${api}/path").Path;`,
		`import F = require("${api}/dpi");`,
		`const r = require("@tauri-apps/" + "api/core");`,
		`import "@tauri-apps/apiary";`,
	].join("\n");
	const imports = moduleImports("test.ts", source);
	for (const path of [
		`${app}feature.ts`,
		`${app}bridge-other/view.ts`,
		"packages/ui/src/view.ts",
	]) {
		expect(checkImports(new Map([[path, imports]]))).toHaveLength(11);
	}
	expect(checkImports(new Map([[`${app}bridge/view.ts`, imports]]))).toEqual([]);
	expect(() => moduleImports("broken.ts", "import {")).toThrow();
});

test("package escape, deep import and app back-edges remain forbidden", () => {
	const path = "packages/ui/src/index.ts";
	const imports = moduleImports(
		path,
		`
		import "../../other/src/a";
		import "./same";
		export * from "@minds/desktop";
		export type { Expr } from "@minds/expression/src/types";
		import("../../../apps/desktop/src/bridge");
	`,
	);
	expect(checkImports(new Map([[path, imports]]))).toHaveLength(4);
});

test("detects eager cycles through index files and re-exports, excluding types and lazy edges", () => {
	const graph = new Map();
	const add = (path, source) => graph.set(path, moduleImports(path, source));
	add("ui/index.ts", 'export { Panel } from "./panel.js";');
	add(
		"ui/panel.tsx",
		'import type { X } from "."; export { type Y } from "."; const later = import(".");',
	);
	expect(checkImports(graph)).toEqual([]);
	add("ui/panel.tsx", 'import { type X, value } from ".";');
	expect(checkImports(graph)).toMatchObject([{ rule: "import-cycle" }]);
});

test("follows exported package entry points across the workspace", () => {
	using temp = mkdtempDisposableSync(join(tmpdir(), "minds-exports-"));
	const root = temp.path;
	put(
		root,
		"packages/one/package.json",
		JSON.stringify({
			name: "@minds/one",
			exports: { "./shared": "./src/shared.ts" },
		}),
	);
	put(
		root,
		"packages/two/package.json",
		JSON.stringify({
			name: "@minds/two",
			exports: "./src/index.ts",
		}),
	);
	put(root, "packages/one/src/shared.ts", 'import "@minds/two";');
	put(root, "packages/two/src/index.ts", 'export type { X } from "@minds/one/shared";');
	expect(checkArchitecture({ root }).violations).toEqual([]);
	put(root, "packages/two/src/index.ts", 'export * from "@minds/one/shared";');
	expect(checkArchitecture({ root }).violations).toMatchObject([{ rule: "import-cycle" }]);
});

test("the real session and git modules stay acyclic and the tour is only loaded lazily", () => {
	const paths = [
		"bridge/index.ts",
		"bridge/session-events.ts",
		"features/workspace/ui/git-panel.tsx",
		"features/workspace/ui/git-change-list.tsx",
		"app/setup-shell.tsx",
	];
	const modules = new Map();
	for (const path of paths) {
		modules.set(app + path, moduleImports(path, readFileSync(app + path, "utf8")));
	}
	expect(checkImports(modules)).toEqual([]);
	expect(modules.get(`${app}bridge/session-events.ts`)).toContainEqual({
		name: "./host",
		kind: "static",
	});
	const tour = modules
		.get(`${app}app/setup-shell.tsx`)
		.filter(({ name }) => name.endsWith("/welcome-tour"));
	expect(tour.map(({ kind }) => kind)).toEqual(["dynamic"]);
});

test("wire vocabulary and Rust imports are confined to the adapter and vendor", () => {
	using temp = mkdtempDisposableSync(join(tmpdir(), "minds-wire-"));
	const root = temp.path;
	put(root, `${app}bridge/bad.ts`, 'const wire = "prompt_result";');
	put(root, "packages/ui/src/bad.ts", "const extension_ui_request = 1;");
	put(root, "crates/domain/src/lib.rs", "use tauri::App; use omp_rpc::Event;");
	put(root, "apps/desktop/src-tauri/src/lib.rs", "use tauri::App; use omp_rpc::Event;");
	put(root, "eval/src/main.rs", "use omp_rpc::Event;");
	put(root, "crates/runtime-omp/src/lib.rs", "use omp_rpc::Event;");
	put(root, "crates/vendor/client/src/lib.rs", "use omp_rpc::Event;\n".repeat(500));
	const { violations } = checkArchitecture({ root });
	expect(violations.filter(({ rule }) => rule === "runtime-isolation")).toHaveLength(5);
	expect(violations.filter(({ rule }) => rule === "dependency-direction")).toHaveLength(1);
	expect(violations).toHaveLength(6);
});

test("manifest checks use the real dependency name even for renamed or target-specific dependencies", () => {
	const dependencies = [
		{ name: "omp-rpc", rename: "protocol" },
		{ name: "tauri", target: "cfg(windows)" },
	];
	const violations = checkManifests([
		{ manifest: "crates/host/Cargo.toml", dependencies },
		{ manifest: "crates/runtime-omp/Cargo.toml", dependencies: [dependencies[0]] },
		{ manifest: "apps/desktop/src-tauri/Cargo.toml", dependencies: [dependencies[1]] },
	]);
	expect(violations.map(({ rule }) => rule)).toEqual(["runtime-isolation", "dependency-direction"]);
});

test("line debt is per path, can only shrink and ends at 400 physical lines", () => {
	using temp = mkdtempDisposableSync(join(tmpdir(), "minds-lines-"));
	const root = temp.path;
	const table = "scripts/gates/line-limits.json";
	const legacy = "crates/old/src/lib.rs";
	put(root, table, JSON.stringify({ [legacy]: 420, "scripts/gone.mjs": 600 }));
	put(root, legacy, "// ok\r\n".repeat(413));
	put(root, "scripts/new.mjs", "// new\n".repeat(401));
	put(root, "apps/desktop/src-tauri/src/new.rs", "\n".repeat(401));
	put(root, "packages/ui/theme.css", "\n".repeat(401));
	put(root, `${app}view.tsx`, "\n".repeat(400));
	const before = checkArchitecture({ root });
	expect(before.violations.filter(({ rule }) => rule === "stale-line-limit")).toHaveLength(2);
	const { violations } = checkArchitecture({ root, tighten: true });
	expect(violations.map(({ rule }) => rule)).toEqual(Array(3).fill("file-length"));
	const limits = () => JSON.parse(readFileSync(join(root, table), "utf8"));
	expect(limits()).toEqual({ [legacy]: 413 });
	put(root, legacy, `${"\n".repeat(413)}x`);
	expect(checkArchitecture({ root, tighten: true }).violations).toHaveLength(4);
	expect(limits()).toEqual({ [legacy]: 413 });
	put(root, legacy, "\n".repeat(400));
	checkArchitecture({ root, tighten: true });
	expect(limits()).toEqual({});
});
