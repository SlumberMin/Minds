#!/usr/bin/env node
// Minds 自有包装：让第三方 design-lint（scripts/design-lint/，原样副本，不修改）支持 OKLCH。
//
// 做法：在页面与设计系统文件交给 design-lint 之前，把每个 oklch() / oklab() 字面量
// 原地换成等价的 hex（超出 sRGB 色域的分量截断）。替换不引入换行，行号保持不变。
//
//   node scripts/design-lint-oklch.mjs <page.html> [<design-system.md|.json>] [--spacing] [--json]
//
// 退出码与 design-lint 一致：0 无违规，1 有违规，2 用法或读取错误。
import { readFileSync } from "node:fs";
import { realpath } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { lintDesign } from "./design-lint/design-lint.mjs";
import { parseDesignSystem } from "./design-lint/design-tokens.mjs";

const OK_FUNC = /\b(oklch|oklab)\(\s*([^()]*)\)/gi;

function clamp(value, low, high) {
	return Math.min(high, Math.max(low, value));
}

function amount(text, percentScale) {
	const value = text.trim();
	return value.endsWith("%")
		? (Number.parseFloat(value) / 100) * percentScale
		: Number.parseFloat(value);
}

function hueDegrees(text) {
	const value = text.trim().toLowerCase();
	const number = Number.parseFloat(value);
	if (value.endsWith("turn")) return number * 360;
	if (value.endsWith("rad")) return (number * 180) / Math.PI;
	if (value.endsWith("grad")) return number * 0.9;
	return number;
}

/** OKLab -> gamma-encoded sRGB bytes (Björn Ottosson's reference matrices). */
function oklabToRgb(L, a, b) {
	const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
	const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
	const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
	const linear = [
		4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
		-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
		-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
	];
	return linear.map((v) => {
		const c = clamp(v, 0, 1);
		const encoded = c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055;
		return Math.round(encoded * 255);
	});
}

function hexByte(value) {
	return value.toString(16).padStart(2, "0");
}

/** Converts one oklch()/oklab() literal to hex, or returns null when it is not a plain literal. */
export function okToHex(kind, inner) {
	const [main, slash] = inner.split("/");
	const parts = main
		.trim()
		.split(/[\s,]+/)
		.filter(Boolean);
	if (parts.length !== 3 || parts.some((part) => !/^[-+.\d]/.test(part))) return null;
	const L = clamp(amount(parts[0], 1), 0, 1);
	let a;
	let b;
	if (kind === "oklch") {
		const chroma = Math.max(0, amount(parts[1], 0.4));
		const h = (hueDegrees(parts[2]) * Math.PI) / 180;
		a = chroma * Math.cos(h);
		b = chroma * Math.sin(h);
	} else {
		a = amount(parts[1], 0.4);
		b = amount(parts[2], 0.4);
	}
	const rgb = oklabToRgb(L, a, b).map(hexByte).join("");
	if (slash === undefined) return `#${rgb}`;
	const alpha = clamp(amount(slash, 1), 0, 1);
	return alpha >= 1 ? `#${rgb}` : `#${rgb}${hexByte(Math.round(alpha * 255))}`;
}

/** Replaces every oklch()/oklab() literal in text with hex; non-literal forms (var() inside) are kept. */
export function expandOk(text) {
	return text.replace(OK_FUNC, (whole, kind, inner) => okToHex(kind.toLowerCase(), inner) ?? whole);
}

function format(file, finding, label) {
	const where = finding.line ? `${file}:${finding.line}` : file;
	const property = finding.property ? ` ${finding.property}:` : "";
	const hint = finding.suggestion ? ` -> ${label}: ${finding.suggestion}` : "";
	return `${where} [${finding.kind}]${property} ${finding.value}${hint}`;
}

function main(argv) {
	const args = argv.filter((arg) => !arg.startsWith("--"));
	const flags = new Set(argv.filter((arg) => arg.startsWith("--")));
	if (args.length < 1 || args.length > 2 || flags.has("--help")) {
		console.error(
			"Usage: node scripts/design-lint-oklch.mjs <page.html> [<design-system.md|.json>] [--spacing] [--json]",
		);
		return 2;
	}
	const [pagePath, systemPath] = args;
	let html;
	let system = null;
	try {
		html = expandOk(readFileSync(pagePath, "utf8"));
	} catch (error) {
		console.error(`Cannot read ${pagePath}: ${error.message}`);
		return 2;
	}
	if (systemPath) {
		try {
			system = parseDesignSystem(expandOk(readFileSync(systemPath, "utf8")), systemPath);
		} catch (error) {
			console.error(`Cannot read design system ${systemPath}: ${error.message}`);
			return 2;
		}
		if (!["colors", "fonts", "spacing", "radii"].some((section) => system[section].length > 0)) {
			console.error(
				`Not a design system: ${systemPath} has no tokens under Colors, Fonts, Spacing or Radii.`,
			);
			return 2;
		}
	}
	const result = lintDesign(html, system, { spacing: flags.has("--spacing") });
	if (flags.has("--json")) {
		console.log(JSON.stringify({ file: pagePath, system: systemPath ?? null, ...result }, null, 2));
	} else {
		for (const note of result.notes) console.log(`note: ${note}`);
		for (const finding of result.violations)
			console.log(format(pagePath, finding, "nearest token"));
		for (const finding of result.warnings)
			console.log(`warning: ${format(pagePath, finding, "fix")}`);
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
