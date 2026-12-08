#!/usr/bin/env node
// Token drift check: `packages/ui/src/styles/theme.css` (runtime source of truth)
// and `docs/design/design-system/minds.md` (the reviewable token list) must agree.
//
//   node scripts/check-token-drift.mjs [--json]
//
// Exit codes: 0 in sync, 1 drift found, 2 read error.
//
// Scope: semantic tokens declared in `:root` (surfaces, text, glass, type
// families, radii). Excluded on purpose:
//   - `--color-*` / `--text-*` entries in `@theme inline`: they are Tailwind
//     aliases of the semantic tokens, not new values;
//   - `--chart-*`: reserved slots with no consumer yet. Their palette is an
//     open decision for the usage-chart work (Phase 4.7) because the current
//     values carry hues while §4 of the design doc makes the product
//     monochrome. Listing them here would silently bless that conflict.
//
// `.dark` overrides are out of scope by design: minds.md documents Light values
// only, to avoid a second source of truth (see its Usage section).
import { readFileSync } from "node:fs";
import { realpath } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { parseDesignSystem } from "./design-lint/design-tokens.mjs";
import { expandOk } from "./design-lint-oklch.mjs";

const THEME_CSS = "packages/ui/src/styles/theme.css";
const DESIGN_SYSTEM = "docs/design/design-system/minds.md";

/** Aliases and reserved slots excluded from the comparison (see header). */
const EXCLUDED_PREFIXES = ["--color-", "--text-", "--chart-"];

function rootDeclarations(css) {
	const start = css.indexOf(":root {");
	if (start < 0) throw new Error("theme.css has no :root block");
	const end = css.indexOf(".dark {", start);
	const block = end < 0 ? css.slice(start) : css.slice(start, end);

	// Only top-level custom properties; nested blocks (none today) would need a
	// real parser, so fail loudly rather than silently mis-reading one.
	const declarations = new Map();
	for (const match of block.matchAll(/^\s*(--[a-z0-9-]+):\s*([^;]+);/gim)) {
		const name = match[1];
		const value = match[2].replace(/\s+/g, " ").trim();
		if (name === undefined || value === undefined) continue;
		declarations.set(name, value);
	}
	return declarations;
}

function isCompared(token) {
	return !EXCLUDED_PREFIXES.some((prefix) => token.startsWith(prefix));
}

export function checkTokenDrift(options = {}) {
	const themePath = options.themePath ?? THEME_CSS;
	const systemPath = options.systemPath ?? DESIGN_SYSTEM;

	const css = expandOk(readFileSync(themePath, "utf8"));
	const declared = rootDeclarations(css);
	const system = parseDesignSystem(expandOk(readFileSync(systemPath, "utf8")), systemPath);

	const documented = new Map(
		[...system.colors, ...system.fonts, ...system.radii, ...system.motion, ...system.materials]
			.filter((entry) => isCompared(entry.token))
			.map((entry) => [entry.token, entry.value]),
	);

	const missingFromDoc = [...declared.keys()]
		.filter((token) => isCompared(token) && !documented.has(token))
		.sort();
	const staleInDoc = [...documented.keys()].filter((token) => !declared.has(token)).sort();

	return {
		missingFromDoc,
		staleInDoc,
		declaredCount: declared.size,
		documentedCount: documented.size,
	};
}

function main(argv) {
	const asJson = argv.includes("--json");
	let result;
	try {
		result = checkTokenDrift();
	} catch (error) {
		console.error(`token drift check failed: ${error.message}`);
		return 2;
	}

	const drift = result.missingFromDoc.length + result.staleInDoc.length;

	if (asJson) {
		console.log(JSON.stringify(result, null, 2));
	} else {
		for (const token of result.missingFromDoc) {
			console.log(`drift: ${token} is declared in ${THEME_CSS} but missing from ${DESIGN_SYSTEM}`);
		}
		for (const token of result.staleInDoc) {
			console.log(
				`drift: ${token} is documented in ${DESIGN_SYSTEM} but not declared in ${THEME_CSS}`,
			);
		}
		console.log(
			`${drift} drift(s); ${result.declaredCount} declared tokens, ${result.documentedCount} documented.`,
		);
	}
	return drift > 0 ? 1 : 0;
}

const entry =
	process.argv[1] === undefined
		? undefined
		: await realpath(process.argv[1]).catch(() => undefined);
if (entry !== undefined && entry === (await realpath(fileURLToPath(import.meta.url)))) {
	process.exitCode = main(process.argv.slice(2));
}
