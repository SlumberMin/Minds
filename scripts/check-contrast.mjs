#!/usr/bin/env node
// Contrast gate for the token pairs the design doc calls hard thresholds
// (docs/design/interface-redesign-proposal.md §14.3).
//
//   node scripts/check-contrast.mjs [--json]
//
// Exit codes: 0 every required pair passes, 1 a pair fails, 2 read error.
//
// Three groups of pairs:
//   - text     4.5:1, both themes, always.
//   - control  3:1, both themes, always: a field's edge and the focus ring are
//              the only things that say where a control is.
//   - divider  3:1, only under `prefers-contrast: more`. Dividers are hairlines
//              by default; that is a deliberate choice, not an oversight, and
//              the media query is where the user gets the stronger version.
//
// Values come from `packages/ui/src/styles/theme.css` — the runtime source of
// truth — so the gate cannot drift from what the app actually paints.
import { readFileSync } from "node:fs";
import { realpath } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { expandOk } from "./design-lint-oklch.mjs";

const THEME_CSS = "packages/ui/src/styles/theme.css";

const TEXT = [
	["foreground", "background", "正文"],
	["muted-foreground", "background", "弱化文字"],
	["muted-foreground", "muted", "弱化文字 / 弱化表面"],
	["muted-foreground", "card", "弱化文字 / 卡片"],
	["card-foreground", "card", "卡片文字"],
	["popover-foreground", "popover", "浮层文字"],
	["primary-foreground", "primary", "主操作文字"],
	["secondary-foreground", "secondary", "次要文字"],
	["accent-foreground", "accent", "悬停文字"],
	["destructive", "background", "危险文字"],
	["destructive-foreground", "destructive", "危险按钮文字"],
	["sidebar-foreground", "sidebar", "侧栏文字"],
];

const CONTROL = [
	["input", "background", "输入框描边"],
	["ring", "background", "焦点环"],
];

const DIVIDER = [
	["border", "background", "分隔线"],
	["sidebar-border", "sidebar", "侧栏分隔线"],
];

function declarations(css, start) {
	const end = css.indexOf("\n}", start);
	const map = new Map();
	for (const match of css.slice(start, end).matchAll(/^\s*(--[a-z0-9-]+):\s*([^;]+);/gim)) {
		if (match[1] !== undefined && match[2] !== undefined) map.set(match[1], match[2].trim());
	}
	return map;
}

function parse(hex) {
	const text = hex.replace("#", "");
	const channel = (index) => Number.parseInt(text.slice(index, index + 2), 16);
	return {
		r: channel(0),
		g: channel(2),
		b: channel(4),
		a: text.length === 8 ? channel(6) / 255 : 1,
	};
}

function luminance({ r, g, b }) {
	const channel = (value) => {
		const c = value / 255;
		return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
	};
	return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/** WCAG relative-contrast ratio, after compositing a translucent colour over the background. */
function contrast(foreground, background) {
	const a = foreground.a;
	const composited = {
		r: foreground.r * a + background.r * (1 - a),
		g: foreground.g * a + background.g * (1 - a),
		b: foreground.b * a + background.b * (1 - a),
	};
	const [high, low] = [luminance(composited), luminance(background)].sort((x, y) => y - x);
	return (high + 0.05) / (low + 0.05);
}

/** Follows `var(--token)` chains, so the contrast-more overrides resolve to a colour. */
function resolve(tokens, value, depth = 0) {
	const reference = value.match(/^var\((--[a-z0-9-]+)\)$/i);
	if (!reference || depth > 8) return value;
	const next = tokens.get(reference[1]);
	return next === undefined ? value : resolve(tokens, next, depth + 1);
}

function measure(tokens, pairs, need) {
	return pairs.map(([foreground, background, label]) => {
		const bg = resolve(tokens, tokens.get(`--${background}`) ?? "");
		const fg = resolve(tokens, tokens.get(`--${foreground}`) ?? "");
		if (!bg.startsWith("#") || !fg.startsWith("#")) {
			return { label, foreground, background, ratio: null, need, ok: false };
		}
		const ratio = contrast(parse(fg), parse(bg));
		return { label, foreground, background, ratio, need, ok: ratio >= need };
	});
}

export function checkContrast(themePath = THEME_CSS) {
	const css = expandOk(readFileSync(themePath, "utf8"));
	const rootStart = css.indexOf(":root {");
	const darkStart = css.indexOf(".dark {");
	const moreStart = css.indexOf("@media (prefers-contrast: more)");
	if (rootStart < 0 || darkStart < 0) throw new Error("theme.css has no :root or .dark block");

	const root = declarations(css, rootStart);
	const dark = declarations(css, darkStart);
	const more = moreStart < 0 ? new Map() : declarations(css, moreStart);

	const themes = [
		{ name: "light", tokens: root },
		{ name: "dark", tokens: dark },
		{ name: "light + more contrast", tokens: new Map([...root, ...more]) },
		{ name: "dark + more contrast", tokens: new Map([...dark, ...more]) },
	];

	const results = [];
	for (const theme of themes) {
		const high = theme.name.endsWith("more contrast");
		results.push({
			theme: theme.name,
			checks: [
				...measure(theme.tokens, TEXT, 4.5),
				...measure(theme.tokens, CONTROL, 3),
				...(high ? measure(theme.tokens, DIVIDER, 3) : []),
			],
		});
	}
	return results;
}

function main(argv) {
	let results;
	try {
		results = checkContrast();
	} catch (error) {
		console.error(`contrast check failed: ${error.message}`);
		return 2;
	}

	const failures = results.flatMap((entry) =>
		entry.checks.filter((check) => !check.ok).map((check) => ({ theme: entry.theme, ...check })),
	);

	if (argv.includes("--json")) {
		console.log(JSON.stringify({ results, failures }, null, 2));
	} else {
		for (const failure of failures) {
			const ratio = failure.ratio === null ? "unresolved" : `${failure.ratio.toFixed(2)}:1`;
			console.log(
				`low contrast: ${failure.theme} — ${failure.label} (--${failure.foreground} on --${failure.background}) ${ratio}, needs ${failure.need}:1`,
			);
		}
		const checked = results.reduce((total, entry) => total + entry.checks.length, 0);
		console.log(`${failures.length} failure(s); ${checked} pair(s) checked across 4 theme modes.`);
	}
	return failures.length > 0 ? 1 : 0;
}

const entry =
	process.argv[1] === undefined
		? undefined
		: await realpath(process.argv[1]).catch(() => undefined);
if (entry !== undefined && entry === (await realpath(fileURLToPath(import.meta.url)))) {
	process.exitCode = main(process.argv.slice(2));
}
