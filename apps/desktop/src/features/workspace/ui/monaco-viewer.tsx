import { useThemeStore } from "@minds/ui";
import Editor, { type OnMount } from "@monaco-editor/react";
import { useEffect, useState } from "react";
import { readWorkspaceFile } from "../../../bridge";
import { configureMonaco } from "./monaco-loader";
import { defineMindsThemes, editorOptions, languageFor } from "./monaco-setup";

// Must run before the first `<Editor>` renders: @monaco-editor/react asks the
// loader for Monaco as it mounts, and an unconfigured loader downloads from a
// CDN — which fails offline and takes the whole view down with it.
configureMonaco();

interface MonacoViewerProps {
	workspaceId: string;
	path: string | null;
}

type State =
	| { phase: "empty" }
	| { phase: "loading" }
	| { phase: "ready"; text: string }
	| { phase: "error"; message: string };

/**
 * Read-only Monaco view of a workspace file.
 *
 * Read-only for now: writing needs a save path that respects the workspace
 * boundary and a dirty-state story, which is its own task. Showing syntax and
 * correct colours is the part that belongs with 3.3.
 */
export function MonacoViewer({ workspaceId, path }: MonacoViewerProps) {
	const [state, setState] = useState<State>({ phase: "empty" });
	const mode = useThemeStore((store) => store.mode);

	useEffect(() => {
		if (!path) {
			setState({ phase: "empty" });
			return;
		}
		let cancelled = false;
		setState({ phase: "loading" });
		void (async () => {
			try {
				const text = await readWorkspaceFile(workspaceId, path);
				if (!cancelled) setState({ phase: "ready", text });
			} catch (error) {
				if (!cancelled) {
					setState({
						phase: "error",
						message: error instanceof Error ? error.message : String(error),
					});
				}
			}
		})();
		return () => {
			cancelled = true;
		};
	}, [workspaceId, path]);

	// `system` follows the OS; the `.dark` class is what the theme store sets.
	const dark =
		mode === "dark" ||
		(mode === "system" &&
			typeof window !== "undefined" &&
			window.matchMedia("(prefers-color-scheme: dark)").matches);

	const onMount: OnMount = (editor, monaco) => {
		// The loader is already configured at module scope; this only defines the
		// themes, which need the live namespace Monaco hands back.
		defineMindsThemes(monaco);
		monaco.editor.setTheme(dark ? "minds-dark" : "minds-light");
		editor.updateOptions(editorOptions());
	};

	if (state.phase === "empty") {
		return (
			<div className="flex flex-1 items-center justify-center">
				<p className="text-2xs text-muted-foreground">从左侧选择文件查看。</p>
			</div>
		);
	}

	if (state.phase === "loading") {
		return (
			<div className="flex flex-1 items-center justify-center" aria-busy="true">
				<p className="text-2xs text-muted-foreground">正在读取…</p>
			</div>
		);
	}

	if (state.phase === "error") {
		return (
			<div className="flex flex-1 flex-col items-center justify-center gap-1.5 px-6 text-center">
				<p role="alert" className="text-sm">
					无法打开这个文件。
				</p>
				<p className="max-w-md text-2xs leading-relaxed text-muted-foreground">{state.message}</p>
			</div>
		);
	}

	return (
		<div className="flex min-h-0 flex-1 flex-col">
			<div className="flex h-8 shrink-0 items-center gap-2 border-b border-border px-3">
				<span className="truncate font-mono text-2xs">{path}</span>
				<span className="ml-auto shrink-0 text-2xs text-muted-foreground">只读</span>
			</div>
			<div className="min-h-0 flex-1">
				<Editor
					key={`${workspaceId}:${path}`}
					value={state.text}
					language={path ? languageFor(path) : "plaintext"}
					theme={dark ? "minds-dark" : "minds-light"}
					loading={<span className="text-2xs text-muted-foreground">正在加载编辑器…</span>}
					onMount={onMount}
				/>
			</div>
		</div>
	);
}
