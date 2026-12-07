/**
 * Monaco setup: one definition of the Minds themes and the language map.
 *
 * Monaco ships its own palettes; using them would put a second colour system in
 * the app. The themes below read the same CSS custom properties the rest of the
 * UI uses, so the editor cannot drift from the design tokens.
 */
import type { editor } from "monaco-editor";

/** Map a file name to a Monaco language id. */
export function languageFor(path: string): string {
	const name = path.split("/").at(-1) ?? path;
	const dot = name.lastIndexOf(".");
	if (dot <= 0) {
		// Dotfiles are usually config; Monaco's plaintext is honest for the rest.
		return name.startsWith(".") ? "plaintext" : "plaintext";
	}
	const extension = name.slice(dot + 1).toLowerCase();
	const map: Record<string, string> = {
		ts: "typescript",
		tsx: "typescript",
		mts: "typescript",
		cts: "typescript",
		js: "javascript",
		jsx: "javascript",
		mjs: "javascript",
		cjs: "javascript",
		rs: "rust",
		py: "python",
		go: "go",
		c: "c",
		h: "c",
		cpp: "cpp",
		hpp: "cpp",
		java: "java",
		rb: "ruby",
		php: "php",
		cs: "csharp",
		kt: "kotlin",
		swift: "swift",
		sh: "shell",
		bash: "shell",
		zsh: "shell",
		ps1: "powershell",
		json: "json",
		jsonc: "json",
		yml: "yaml",
		yaml: "yaml",
		toml: "ini",
		ini: "ini",
		md: "markdown",
		markdown: "markdown",
		html: "html",
		htm: "html",
		css: "css",
		scss: "scss",
		less: "less",
		sql: "sql",
		xml: "xml",
		svg: "xml",
		dockerfile: "dockerfile",
	};
	return map[extension] ?? "plaintext";
}

/** Read a CSS custom property from the document, with a fallback. */
function token(name: string, fallback: string): string {
	if (typeof document === "undefined") return fallback;
	const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
	return value.length > 0 ? value : fallback;
}

/**
 * A design token expressed as a colour Monaco will accept.
 *
 * Monaco's tokenizer matches theme colours against `/^#?([0-9A-Fa-f]{6})([0-9A-Fa-f]{2})?$/`
 * — hex only. Neither `oklch()` nor `rgb()` is accepted, and an accepted-looking
 * but unsupported value throws `Illegal value for token color`, which aborts the
 * mount and blanks the view. The tokens are authored in OKLCH, so each one is
 * painted into a 1×1 canvas and read back as channels — the canvas compositor is
 * the only reliable conversion here, because `getComputedStyle().color` hands
 * OKLCH straight back in WebView2.
 */
function color(name: string, fallback: string): string {
	const raw = token(name, fallback);
	if (typeof document === "undefined") return fallback;
	if (!raw.includes("oklch") && !raw.includes("rgb")) return raw;
	const canvas = document.createElement("canvas");
	canvas.width = 1;
	canvas.height = 1;
	const context = canvas.getContext("2d");
	if (!context) return fallback;
	// Start transparent so a value with alpha keeps it.
	context.clearRect(0, 0, 1, 1);
	context.fillStyle = raw;
	// An unparseable colour leaves `fillStyle` at its default black.
	context.fillRect(0, 0, 1, 1);
	const data = context.getImageData(0, 0, 1, 1).data;
	const red = data[0] ?? 0;
	const green = data[1] ?? 0;
	const blue = data[2] ?? 0;
	const alpha = data[3] ?? 255;
	if (red === 0 && green === 0 && blue === 0 && alpha === 0) return fallback;
	const hex = `#${[red, green, blue].map((channel) => channel.toString(16).padStart(2, "0")).join("")}`;
	return alpha === 255 ? hex : `${hex}${alpha.toString(16).padStart(2, "0")}`;
}

/**
 * Define the Light and Dark editor themes from the design tokens.
 *
 * Colours go through `color()` because Monaco cannot parse `oklch()`. Converting
 * at the boundary keeps one source of truth: the tokens stay OKLCH everywhere
 * else, and the editor receives the same colour the rest of the UI renders.
 */
export function defineMindsThemes(monaco: typeof import("monaco-editor")): void {
	monaco.editor.defineTheme("minds-light", {
		base: "vs",
		inherit: true,
		rules: [],
		colors: {
			"editor.background": color("--background", "#fbfbfb"),
			"editor.foreground": color("--foreground", "#2a2a2a"),
			"editorLineNumber.foreground": color("--muted-foreground", "#6b6b6b"),
			"editorLineNumber.activeForeground": color("--foreground", "#2a2a2a"),
			"editor.selectionBackground": color("--selection", "rgba(0,0,0,0.12)"),
			"editor.lineHighlightBackground": color("--accent", "#f0f0f0"),
			"editorCursor.foreground": color("--foreground", "#2a2a2a"),
			"editorWidget.background": color("--popover", "#ffffff"),
			"editorWidget.border": color("--border", "#e5e5e5"),
			"editorIndentGuide.background1": color("--border", "#e5e5e5"),
			"scrollbarSlider.background": color("--border", "rgba(0,0,0,0.1)"),
		},
	});

	monaco.editor.defineTheme("minds-dark", {
		base: "vs-dark",
		inherit: true,
		rules: [],
		colors: {
			"editor.background": color("--background", "#252525"),
			"editor.foreground": color("--foreground", "#ededed"),
			"editorLineNumber.foreground": color("--muted-foreground", "#9e9e9e"),
			"editorLineNumber.activeForeground": color("--foreground", "#ededed"),
			"editor.selectionBackground": color("--selection", "rgba(255,255,255,0.16)"),
			"editor.lineHighlightBackground": color("--accent", "#454545"),
			"editorCursor.foreground": color("--foreground", "#ededed"),
			"editorWidget.background": color("--popover", "#303030"),
			"editorWidget.border": color("--border", "rgba(255,255,255,0.09)"),
			"editorIndentGuide.background1": color("--border", "rgba(255,255,255,0.09)"),
			"scrollbarSlider.background": color("--border", "rgba(255,255,255,0.1)"),
		},
	});
}

/** Shared editor options: read-only by default until editing lands (3.3). */
export function editorOptions(): editor.IStandaloneEditorConstructionOptions {
	return {
		readOnly: true,
		domReadOnly: true,
		minimap: { enabled: false },
		lineNumbersMinChars: 3,
		scrollBeyondLastLine: false,
		renderLineHighlight: "line",
		fontSize: 12,
		fontFamily: token("--font-mono", "monospace").replace(/"/g, ""),
		fontLigatures: false,
		smoothScrolling: true,
		automaticLayout: true,
		padding: { top: 8, bottom: 8 },
		scrollbar: { verticalScrollbarSize: 10, horizontalScrollbarSize: 10 },
		contextmenu: false,
		folding: true,
		wordWrap: "off",
		overviewRulerBorder: false,
	};
}
