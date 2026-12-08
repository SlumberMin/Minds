#!/usr/bin/env node
// Lints the app's real stylesheets against the design-system token list.
//
//   node scripts/design-lint-app.mjs [--json]
//
// `design-lint-oklch.mjs` checks one HTML page. The app has no such page: its
// colours live in the CSS files imported by `styles/index.css` plus the shell
// HTML. This script concatenates them into one synthetic page so the same
// third-party linter applies, with OKLCH expanded to hex first.
//
// Why this exists: before it, `bun run design:lint` only linted
// `apps/desktop/index.html`, which contains no colour at all — a gate that
// reported success while checking nothing.
//
// Exit codes: 0 no violations, 1 violations, 2 read error.
import { readFileSync } from "node:fs";
import { realpath } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { lintDesign } from "./design-lint/design-lint.mjs";
import { parseDesignSystem } from "./design-lint/design-tokens.mjs";
import { expandOk } from "./design-lint-oklch.mjs";

const DESIGN_SYSTEM = "docs/design/design-system/minds.md";

/**
 * Mirror of the private `format` helper in the vendored linter. Duplicated
 * rather than imported because the vendored copy must stay unmodified
 * (AGENTS.md rule 7 / THIRD-PARTY-NOTICES).
 */
function format(file, finding, label) {
	const where = finding.line ? `${file}:${finding.line}` : file;
	const property = finding.property ? ` ${finding.property}:` : "";
	const hint = finding.suggestion ? ` -> ${label}: ${finding.suggestion}` : "";
	return `${where} [${finding.kind}]${property} ${finding.value}${hint}`;
}

/** Stylesheets the app actually loads, in import order. */
const STYLESHEETS = [
	"packages/ui/src/styles/theme.css",
	"packages/ui/src/styles/glass.css",
	"apps/desktop/src/styles/index.css",
	"apps/desktop/src/features/glass/ui/glass-overlay.css",
];

const PAGE = "apps/desktop/index.html";

/**
 * Wrap each sheet in a `<style>` block. Two adjustments are applied first:
 *
 * 1. the `.dark { … }` block is removed — minds.md documents Light values only
 *    on purpose (single source of truth), so dark overrides would all report as
 *    unknown colours;
 * 2. `--chart-*` declarations are dropped — they are reserved slots with no
 *    consumer yet, and their palette is an open decision (see minds.md Usage).
 *    Linting them would either force a premature grayscale choice or make the
 *    gate permanently red.
 *
 * Line numbers within a sheet are preserved because the wrapper adds no
 * newlines before the content.
 */
function prepare(css) {
	return css
		.replace(/\.dark\s*\{[^}]*\}/g, (block) => block.replace(/[^\n]/g, " "))
		.replace(/^\s*--chart-[0-9]+:.*$/gm, (line) => line.replace(/[^\n]/g, " "));
}

function buildSource() {
	const page = readFileSync(PAGE, "utf8");
	const head = page.slice(0, page.indexOf("</head>") + "</head>".length);
	const sheets = STYLESHEETS.map(
		(path) => `<style data-src="${path}">${prepare(readFileSync(path, "utf8"))}</style>`,
	);
	return `${head}\n${sheets.join("\n")}\n</body></html>`;
}

function main(argv) {
	const asJson = argv.includes("--json");
	let source;
	let system;
	try {
		const raw = buildSource();
		source = expandOk(raw);
		system = parseDesignSystem(expandOk(readFileSync(DESIGN_SYSTEM, "utf8")), DESIGN_SYSTEM);
	} catch (error) {
		console.error(`Cannot read sources: ${error.message}`);
		return 2;
	}

	const result = lintDesign(source, system, {});
	if (asJson) {
		console.log(JSON.stringify({ files: STYLESHEETS, page: PAGE, ...result }, null, 2));
	} else {
		for (const finding of result.violations) {
			console.log(format(STYLESHEETS.join(" + "), finding, "nearest token"));
		}
		for (const finding of result.warnings) {
			console.log(`warning: ${format(STYLESHEETS.join(" + "), finding, "fix")}`);
		}
		console.log(
			`${result.violations.length} violation(s), ${result.warnings.length} warning(s); ${result.stats.colors} distinct colors, ${result.stats.families} font families.`,
		);
	}
	return result.violations.length > 0 ? 1 : 0;
}

const entry =
	process.argv[1] === undefined
		? undefined
		: await realpath(process.argv[1]).catch(() => undefined);
if (entry !== undefined && entry === (await realpath(fileURLToPath(import.meta.url)))) {
	process.exitCode = main(process.argv.slice(2));
}
