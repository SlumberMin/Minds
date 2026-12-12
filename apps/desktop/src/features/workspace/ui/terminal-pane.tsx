import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { useEffect, useRef, useState } from "react";
import "@xterm/xterm/css/xterm.css";
import { useThemeStore } from "@minds/ui";
import {
	closeTerminal,
	onTerminalOutput,
	openTerminal,
	resizeTerminal,
	writeTerminal,
} from "../../../bridge/terminal";

interface TerminalPaneProps {
	/** Workspace whose root the shell starts in; `null` uses the default. */
	workspaceId: string | null;
}

/** Whether the app is currently dark, following the theme store's rule. */
function currentDark(): boolean {
	if (typeof document === "undefined") return false;
	return document.documentElement.classList.contains("dark");
}

/** The terminal palette: chrome from tokens, ANSI left to xterm. */
function terminalTheme(dark: boolean): Terminal["options"]["theme"] {
	return {
		background: cssVar("--background", dark ? "#252525" : "#fbfbfb"),
		foreground: cssVar("--foreground", dark ? "#ededed" : "#2a2a2a"),
		cursor: cssVar("--foreground", dark ? "#ededed" : "#2a2a2a"),
		selectionBackground: cssVar("--selection", "rgba(128,128,128,0.3)"),
	};
}

/** Read the design tokens the terminal should use. */
function cssVar(name: string, fallback: string): string {
	if (typeof document === "undefined") return fallback;
	const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
	return value.length > 0 ? value : fallback;
}

/**
 * One shell in a pty, rendered by xterm.
 *
 * xterm owns the pty: it answers ConPTY's device-status queries, decodes UTF-8
 * and ANSI, and reports resizes. The Rust side only moves bytes, which is why a
 * full-screen program behaves the same here as in a real terminal.
 */
export function TerminalPane({ workspaceId }: TerminalPaneProps) {
	const containerRef = useRef<HTMLDivElement | null>(null);
	const terminalRef = useRef<Terminal | null>(null);
	const sessionRef = useRef<string | null>(null);
	const [error, setError] = useState<string | null>(null);

	// The theme is read when the pane mounts; a later change is applied by the
	// second effect below, so the shell is never restarted for a colour change.
	const initialDark = useRef<boolean | null>(null);

	useEffect(() => {
		const container = containerRef.current;
		if (!container) return;

		const dark = currentDark();
		initialDark.current = dark;

		const terminal = new Terminal({
			fontFamily: cssVar("--font-mono", "monospace").replace(/"/g, ""),
			fontSize: 12,
			cursorBlink: true,
			// A terminal's palette cannot come from semantic tokens: ANSI colours
			// are fixed names the shell emits. The background/foreground do come
			// from the design system, so the pane still belongs to the app.
			theme: terminalTheme(dark),
			scrollback: 5_000,
			allowProposedApi: false,
		});
		const fit = new FitAddon();
		terminal.loadAddon(fit);
		terminal.open(container);
		fit.fit();
		terminalRef.current = terminal;

		let disposed = false;
		let unlisten: (() => void) | null = null;
		const observers = new Map<Element, ResizeObserver>();

		void (async () => {
			try {
				const opened = await openTerminal(workspaceId, terminal.rows, terminal.cols);
				if (disposed) {
					void closeTerminal(opened.id);
					return;
				}
				sessionRef.current = opened.id;

				unlisten = await onTerminalOutput((output) => {
					if (output.sessionId !== opened.id) return;
					if (output.exited) {
						terminal.write(
							`\r\n\x1b[2m[进程已退出${output.exitCode !== null ? `，代码 ${output.exitCode}` : ""}]\x1b[0m\r\n`,
						);
						return;
					}
					terminal.write(output.data);
				});

				if (disposed) {
					// Unmounted while registering: release the just-acquired
					// listener instead of leaking it past cleanup.
					unlisten();
					return;
				}

				// Typing goes to the pty as bytes; xterm's encoder handles it.
				terminal.onData((data) => {
					void writeTerminal(opened.id, data);
				});

				terminal.onResize(({ rows, cols }) => {
					void resizeTerminal(opened.id, rows, cols);
				});

				// Refit when the pane changes size, then tell the shell.
				const observer = new ResizeObserver(() => {
					fit.fit();
				});
				observer.observe(container);
				// Torn down in the effect's cleanup, not through a terminal hook:
				// xterm has no dispose subscription in this version.
				observers.set(container, observer);
			} catch (failure) {
				if (!disposed) {
					setError(failure instanceof Error ? failure.message : String(failure));
				}
			}
		})();

		return () => {
			disposed = true;
			const session = sessionRef.current;
			sessionRef.current = null;
			unlisten?.();
			for (const observer of observers.values()) observer.disconnect();
			observers.clear();
			terminal.dispose();
			terminalRef.current = null;
			if (session) void closeTerminal(session);
		};
	}, [workspaceId]);

	// Follow the theme without tearing down the shell: subscribe to the store
	// outside render, so the main effect does not depend on it.
	useEffect(() => {
		const apply = (): void => {
			const terminal = terminalRef.current;
			if (!terminal) return;
			terminal.options.theme = terminalTheme(currentDark());
		};
		apply();
		return useThemeStore.subscribe((state, previous) => {
			if (state.mode !== previous.mode) apply();
		});
	}, []);

	if (error) {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1.5 px-6 text-center">
				<p role="alert" className="text-sm">
					无法启动终端。
				</p>
				<p className="max-w-md text-2xs leading-relaxed text-muted-foreground">{error}</p>
			</div>
		);
	}

	return (
		<div className="flex h-full min-h-0 flex-col">
			<div
				role="toolbar"
				aria-label="终端"
				className="flex h-7 shrink-0 items-center gap-2 border-b border-border px-2"
			>
				<span className="text-2xs font-medium">终端</span>
				<span className="truncate rounded-sm bg-muted px-1.5 font-mono text-2xs text-muted-foreground">
					{workspaceId === null ? "默认目录" : "工作区根目录"}
				</span>
				<button
					type="button"
					title="清屏"
					aria-label="清屏"
					className="minds-pressable ml-auto grid size-5 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
					onClick={() => terminalRef.current?.clear()}
				>
					<svg
						aria-hidden="true"
						viewBox="0 0 16 16"
						className="size-3.5"
						fill="none"
						stroke="currentColor"
						strokeWidth="1.4"
						strokeLinecap="round"
					>
						<path d="M3 4h10M6 4V3h4v1M4.5 4l.6 9h5.8l.6-9" />
					</svg>
				</button>
			</div>
			<div ref={containerRef} className="min-h-0 flex-1 overflow-hidden pl-2" />
		</div>
	);
}
