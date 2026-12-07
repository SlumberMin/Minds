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
 * Define the Light and Dark editor themes from the design tokens.
 *
 * `oklch()` values are passed through unchanged: Monaco's theme colours are CSS
 * colours, and the browser resolves them, so the editor matches exactly rather
 * than approximating with hand-picked hex values.
 */
export function defineMindsThemes(monaco: typeof import("monaco-editor")): void {
	monaco.editor.defineTheme("minds-light", {
		base: "vs",
		inherit: true,
		rules: [],
		colors: {
			"editor.background": token("--background", "#fbfbfb"),
			"editor.foreground": token("--foreground", "#2a2a2a"),
			"editorLineNumber.foreground": token("--muted-foreground", "#6b6b6b"),
			"editorLineNumber.activeForeground": token("--foreground", "#2a2a2a"),
			"editor.selectionBackground": token("--selection", "rgba(0,0,0,0.12)"),
			"editor.lineHighlightBackground": token("--accent", "#f0f0f0"),
			"editorCursor.foreground": token("--foreground", "#2a2a2a"),
			"editorWidget.background": token("--popover", "#ffffff"),
			"editorWidget.border": token("--border", "#e5e5e5"),
			"editorIndentGuide.background1": token("--border", "#e5e5e5"),
			"scrollbarSlider.background": token("--border", "rgba(0,0,0,0.1)"),
		},
	});

	monaco.editor.defineTheme("minds-dark", {
		base: "vs-dark",
		inherit: true,
		rules: [],
		colors: {
			"editor.background": token("--background", "#252525"),
			"editor.foreground": token("--foreground", "#ededed"),
			"editorLineNumber.foreground": token("--muted-foreground", "#9e9e9e"),
			"editorLineNumber.activeForeground": token("--foreground", "#ededed"),
			"editor.selectionBackground": token("--selection", "rgba(255,255,255,0.16)"),
			"editor.lineHighlightBackground": token("--accent", "#454545"),
			"editorCursor.foreground": token("--foreground", "#ededed"),
			"editorWidget.background": token("--popover", "#303030"),
			"editorWidget.border": token("--border", "rgba(255,255,255,0.09)"),
			"editorIndentGuide.background1": token("--border", "rgba(255,255,255,0.09)"),
			"scrollbarSlider.background": token("--border", "rgba(255,255,255,0.1)"),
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
