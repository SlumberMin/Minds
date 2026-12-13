#!/usr/bin/env node
// Clip audit: the rules that keep a dense desktop UI precise instead of soft.
//
//   node scripts/check-clip.mjs [--json]
//
// Exit codes: 0 clean, 1 violations, 2 read error.
//
// What it enforces (docs/research/30-ui-refinement-plan.md §5):
//   1. `shadow-*` utilities only where something actually floats — the single
//      `shadow-popover` token. A shadow on a content card is the tell of a
//      generated UI; content is flat and separated by hairlines.
//   2. `rounded-*` and `shadow-*` never on the same element: the rounded edge
//      and the shadow belong to different layers, otherwise the corner clips
//      its own shadow.
//   3. At most four type sizes per component file — enough for a heading, a
//      body, a label and a caption, and no more.
//   4. Font sizes come from the scale (`var(--text-*)`), never a literal px.
//   5. Floating shadows in CSS go through `var(--shadow-popover)`; only the
//      material and motion stylesheets may define their own, because that is
//      where the glass tiers and the raised-control language live.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { realpath } from "node:fs/promises";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

const ROOTS = ["apps/desktop/src", "packages/ui/src"];
const ALLOWED_SHADOW_UTILITIES = new Set(["shadow-popover", "shadow-none"]);
const MAX_FONT_SIZES = 4;
/** Stylesheets that define the glass tiers and the raised-control language. */
const MATERIAL_FILES = new Set([
	"packages/ui/src/styles/glass.css",
	"packages/ui/src/styles/motion-controls.css",
	"packages/ui/src/styles/motion.css",
	"apps/desktop/src/features/glass/ui/glass-overlay.css",
]);

const SIZE_UTILITY = /(?<![\w-])text-(2xs|2xl|3xl|xs|sm|base|lg|xl)\b/g;
const SHADOW_UTILITY = /(?<![\w-])shadow-[a-z0-9-]+\b/g;
const ROUNDED_UTILITY = /(?<![\w-])rounded-[a-z0-9-]+\b/g;
const LITERAL_FONT_SIZE = /font-size:\s*(\d+(?:\.\d+)?)px/g;
const LARGE_LENGTH = /(\d+(?:\.\d+)?)px/g;

function walk(directory) {
	const files = [];
	for (const entry of readdirSync(directory)) {
		const path = join(directory, entry);
		if (statSync(path).isDirectory()) files.push(...walk(path));
		else if (/\.(tsx|css)$/.test(entry) && !/\.test\.tsx$/.test(entry)) files.push(path);
	}
	return files;
}

function lineOf(source, index) {
	return source.slice(0, index).split("\n").length;
}

/**
 * Every `className` value in a TSX file, with where it starts.
 *
 * The value is either a quoted string or a `{…}` expression; both are read to
 * their real end so a multi-line `cn(…)` call is captured whole.
 */
function classNameValues(source) {
	const values = [];
	for (
		let index = source.indexOf("className=");
		index >= 0;
		index = source.indexOf("className=", index + 1)
	) {
		const start = index + "className=".length;
		const open = source[start];
		let end = start;
		if (open === '"' || open === "'") {
			end = source.indexOf(open, start + 1);
		} else if (open === "{") {
			let depth = 0;
			for (let cursor = start; cursor < source.length; cursor += 1) {
				const char = source[cursor];
				if (char === '"' || char === "'" || char === "`") {
					cursor = source.indexOf(char, cursor + 1);
					continue;
				}
				if (char === "{") depth += 1;
				else if (char === "}") {
					depth -= 1;
					if (depth === 0) {
						end = cursor;
						break;
					}
				}
			}
		}
		if (end > start)
			values.push({ line: lineOf(source, index), text: source.slice(start, end + 1) });
	}
	return values;
}

/** Flat rule blocks: `{ selector, body }`. Nested at-rules are flattened. */
function cssBlocks(source) {
	const blocks = [];
	let selectorStart = 0;
	let depth = 0;
	let bodyStart = 0;
	for (let index = 0; index < source.length; index += 1) {
		const char = source[index];
		if (char === "{") {
			if (depth === 0) bodyStart = index + 1;
			depth += 1;
			continue;
		}
		if (char !== "}") continue;
		depth -= 1;
		if (depth > 0) continue;
		const selector = source.slice(selectorStart, bodyStart - 1);
		blocks.push({
			selector: selector.replace(/\s+/g, " ").trim(),
			body: source.slice(bodyStart, index),
			line: lineOf(source, bodyStart),
		});
		selectorStart = index + 1;
	}
	return blocks;
}

function checkComponentFile(file, source, findings) {
	for (const value of classNameValues(source)) {
		const shadows = value.text.match(SHADOW_UTILITY) ?? [];
		const rounded = value.text.match(ROUNDED_UTILITY) ?? [];
		for (const shadow of shadows) {
			if (!ALLOWED_SHADOW_UTILITIES.has(shadow)) {
				findings.push({
					file,
					line: value.line,
					rule: "flat-content",
					detail: `${shadow} — only shadow-popover may float`,
				});
			}
		}
		if (shadows.length > 0 && rounded.length > 0) {
			findings.push({
				file,
				line: value.line,
				rule: "layered-clip",
				detail: `${rounded[0]} and ${shadows[0]} on one element — split the layers`,
			});
		}
	}

	const sizes = new Set(source.match(SIZE_UTILITY) ?? []);
	if (sizes.size > MAX_FONT_SIZES) {
		findings.push({
			file,
			line: 1,
			rule: "type-scale",
			detail: `${sizes.size} type sizes (${[...sizes].sort().join(", ")}) — at most ${MAX_FONT_SIZES}`,
		});
	}
}

function checkStyleFile(file, source, findings) {
	for (const match of source.matchAll(LITERAL_FONT_SIZE)) {
		findings.push({
			file,
			line: lineOf(source, match.index),
			rule: "type-scale",
			detail: `font-size: ${match[1]}px — use var(--text-*)`,
		});
	}

	if (MATERIAL_FILES.has(file)) return;
	for (const block of cssBlocks(source)) {
		if (block.selector.includes(":focus")) continue;
		for (const match of block.body.matchAll(/box-shadow:([^;]+);/g)) {
			const value = match[1];
			if (value.includes("var(--shadow-popover)")) continue;
			const largest = [...value.matchAll(LARGE_LENGTH)].map((length) => Number(length[1]));
			if (largest.some((length) => length >= 8)) {
				findings.push({
					file,
					line: block.line,
					rule: "float-shadow",
					detail: `${block.selector} — use var(--shadow-popover)`,
				});
			}
		}
	}
}

export function checkClip(options = {}) {
	const roots = options.roots ?? ROOTS;
	const findings = [];
	let scanned = 0;

	for (const root of roots) {
		for (const path of walk(root)) {
			const file = relative(process.cwd(), path).split(sep).join("/");
			const source = readFileSync(path, "utf8");
			scanned += 1;
			if (file.endsWith(".css")) checkStyleFile(file, source, findings);
			else checkComponentFile(file, source, findings);
		}
	}

	return { findings, scanned };
}

function main(argv) {
	const asJson = argv.includes("--json");
	let result;
	try {
		result = checkClip();
	} catch (error) {
		console.error(`clip audit failed: ${error.message}`);
		return 2;
	}

	if (asJson) {
		console.log(JSON.stringify(result, null, 2));
	} else {
		for (const finding of result.findings) {
			console.log(`${finding.file}:${finding.line} [${finding.rule}] ${finding.detail}`);
		}
		console.log(`${result.findings.length} violation(s); ${result.scanned} files scanned.`);
	}
	return result.findings.length > 0 ? 1 : 0;
}

const entry =
	process.argv[1] === undefined
		? undefined
		: await realpath(process.argv[1]).catch(() => undefined);
if (entry !== undefined && entry === (await realpath(fileURLToPath(import.meta.url)))) {
	process.exitCode = main(process.argv.slice(2));
}
